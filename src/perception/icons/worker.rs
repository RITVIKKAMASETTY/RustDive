//! The slow half of icon reading. It runs on its own thread, so the agent doesn't wait for it.

use super::{
    boxes::IconBox, cache::CaptionCache, captioner::Captioner, detector::Detector,
    files::models_folder,
};
use crate::capture::diff::{Change, compare};
use anyhow::Result;
use image::{DynamicImage, RgbImage, RgbaImage};
use objc2::rc::autoreleasepool;
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, TryRecvError},
    },
};

pub enum Job {
    /// Find the icons on this screen. The number comes back with the answer.
    Search(u64, RgbaImage),
    /// Describe these icons when there's nothing more urgent. Replaces any still waiting.
    Describe(VecDeque<RgbImage>),
}

pub type Found = (u64, Result<Vec<IconBox>>);

/// What the worker needs from the models. Tests use a pretend version.
pub trait Models {
    fn find(&mut self, screen: &RgbaImage) -> Result<Vec<IconBox>>;
    fn describe(&mut self, icon: &RgbImage) -> Result<String>;
}

pub struct RealModels {
    detector: Detector,
    captioner: Captioner,
    last: LastSearch,
}

impl RealModels {
    pub fn load() -> Result<Self> {
        let folder = models_folder();

        Ok(Self {
            detector: Detector::load(&folder)?,
            captioner: Captioner::load(&folder)?,
            last: LastSearch::default(),
        })
    }
}

impl Models for RealModels {
    fn find(&mut self, screen: &RgbaImage) -> Result<Vec<IconBox>> {
        self.last.find(screen, || {
            let picture = DynamicImage::ImageRgba8(screen.clone()).to_rgb8();
            // macOS leaves temporary objects behind on a thread. The pool clears them away.
            autoreleasepool(|_| self.detector.find(&picture))
        })
    }

    fn describe(&mut self, icon: &RgbImage) -> Result<String> {
        autoreleasepool(|_| self.captioner.describe(icon))
    }
}

/// Where icons were found last time, because searching again is slow and an unchanged screen has
/// its icons in the same places.
#[derive(Default)]
struct LastSearch(Option<(RgbaImage, Vec<IconBox>)>);

impl LastSearch {
    /// Runs `search` only if the screen has changed.
    fn find(
        &mut self,
        screen: &RgbaImage,
        search: impl FnOnce() -> Result<Vec<IconBox>>,
    ) -> Result<Vec<IconBox>> {
        if let Some((before, found)) = &self.0
            && compare(before, screen) == Change::None
        {
            return Ok(found.clone());
        }

        let found = search()?;
        self.0 = Some((screen.clone(), found.clone()));

        Ok(found)
    }
}

/// Does jobs until the other side goes away. Searching always comes before describing.
pub fn work<M: Models>(
    load: impl FnOnce() -> Result<M>,
    jobs: &Receiver<Job>,
    found: &Sender<Found>,
    captions: &Mutex<CaptionCache>,
) {
    let mut models = match load() {
        Ok(models) => models,
        Err(error) => {
            // Say so in the answer to the first question, then give up.
            if let Ok(Job::Search(number, _)) = jobs.recv() {
                found.send((number, Err(error))).ok();
            }
            return;
        }
    };
    let mut to_describe: VecDeque<RgbImage> = VecDeque::new();

    loop {
        // With nothing left to describe, sleep until a job comes. Otherwise only check for one.
        let job = match to_describe.pop_front() {
            None => jobs.recv().ok(),
            Some(icon) => match jobs.try_recv() {
                Ok(job) => {
                    to_describe.push_front(icon);
                    Some(job)
                }
                Err(TryRecvError::Disconnected) => None,
                // The same icon can be on the screen more than once.
                Err(TryRecvError::Empty) if captions.lock().unwrap().get(&icon).is_some() => continue,
                Err(TryRecvError::Empty) => {
                    match models.describe(&icon) {
                        Ok(caption) => captions.lock().unwrap().add(&icon, caption),
                        Err(error) => {
                            eprintln!("  Could not describe an icon: {error:#}");
                            to_describe.clear();
                        }
                    }
                    continue;
                }
            },
        };

        match job {
            Some(Job::Search(number, screen)) => {
                found.send((number, models.find(&screen))).ok();
            }
            Some(Job::Describe(icons)) => to_describe = icons,
            // The agent has finished.
            None => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::bail;
    use std::{
        sync::{Arc, mpsc},
        thread,
        time::Duration,
    };

    #[test]
    fn only_searches_again_when_the_screen_changes() {
        let screen = |brightness| RgbaImage::from_pixel(64, 64, image::Rgba([brightness; 4]));
        let icon = IconBox { left: 1.0, top: 1.0, right: 9.0, bottom: 9.0, confidence: 0.9 };
        let mut last = LastSearch::default();

        assert_eq!(last.find(&screen(10), || Ok(vec![icon])).unwrap(), [icon]);
        assert_eq!(last.find(&screen(10), || panic!("searched again")).unwrap(), [icon]);
        assert!(last.find(&screen(200), || Ok(vec![])).unwrap().is_empty());
        assert!(last.find(&screen(200), || panic!("searched again")).unwrap().is_empty());
    }

    struct Pretend;

    impl Models for Pretend {
        fn find(&mut self, _: &RgbaImage) -> Result<Vec<IconBox>> {
            Ok(vec![IconBox { left: 0.0, top: 0.0, right: 9.0, bottom: 9.0, confidence: 0.9 }])
        }

        fn describe(&mut self, icon: &RgbImage) -> Result<String> {
            Ok(format!("Icon {}", icon.get_pixel(0, 0)[0]))
        }
    }

    #[test]
    fn answers_searches_and_describes_icons_in_between() {
        let (send_job, jobs) = mpsc::channel();
        let (send_found, found) = mpsc::channel();
        let captions = Arc::new(Mutex::new(CaptionCache::default()));
        let icon = RgbImage::from_pixel(8, 8, image::Rgb([200; 3]));

        let shared = captions.clone();
        let worker = thread::spawn(move || work(|| Ok(Pretend), &jobs, &send_found, &shared));

        send_job.send(Job::Describe(VecDeque::from([icon.clone()]))).unwrap();
        send_job.send(Job::Search(7, RgbaImage::new(8, 8))).unwrap();
        let (number, boxes) = found.recv().unwrap();
        assert_eq!((number, boxes.unwrap().len()), (7, 1));

        while captions.lock().unwrap().get(&icon).is_none() {
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(captions.lock().unwrap().get(&icon), Some("Icon 200"));

        // Hanging up must end the thread.
        drop(send_job);
        worker.join().unwrap();
    }

    #[test]
    fn reports_models_that_do_not_load() {
        let (send_job, jobs) = mpsc::channel();
        let (send_found, found) = mpsc::channel();
        send_job.send(Job::Search(1, RgbaImage::new(8, 8))).unwrap();

        work(|| -> Result<Pretend> { bail!("damaged") }, &jobs, &send_found, &Mutex::default());

        assert!(found.recv().unwrap().1.is_err());
    }
}
