use std::{
    fmt,
    time::{Duration, Instant},
};

/// How long each part of looking at the screen took.
#[derive(Debug, Default, Clone)]
pub struct Timings(Vec<(&'static str, Duration)>);

impl Timings {
    /// Does some work and notes how long it took.
    pub fn measure<T>(&mut self, name: &'static str, work: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let result = work();
        self.0.push((name, started.elapsed()));

        result
    }
}

impl fmt::Display for Timings {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let total: Duration = self.0.iter().map(|(_, time)| *time).sum();

        for (name, time) in &self.0 {
            write!(f, "{name} {} ms, ", time.as_millis())?;
        }

        write!(f, "total {} ms", total.as_millis())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_the_result_and_adds_up_the_times() {
        let mut timings = Timings::default();
        assert_eq!(timings.measure("adding", || 1 + 1), 2);

        timings.0 = vec![("OCR", Duration::from_millis(300)), ("icons", Duration::from_millis(200))];
        assert_eq!(timings.to_string(), "OCR 300 ms, icons 200 ms, total 500 ms");
    }
}
