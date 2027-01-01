//! Safe wrappers around the macOS Accessibility functions, so `unsafe` stays in this file.

use super::element::Frame;
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFRetained, CFString, CFType, CGPoint, CGSize,
};
use std::ptr::{self, NonNull};

/// How long to wait for an app that isn't responding.
const TIMEOUT_SECONDS: f32 = 0.5;

/// Far deeper than any real window.
const MAX_PARENTS: usize = 100;

/// A live link to something on the screen, owned by another app.
#[derive(Clone)]
pub struct AxElement(CFRetained<AXUIElement>);

impl AxElement {
    pub fn app(pid: i32) -> Self {
        // SAFETY: any pid is accepted; a wrong one only makes later reads fail.
        Self::with_timeout(unsafe { AXUIElement::new_application(pid) })
    }

    pub fn whole_system() -> Self {
        // SAFETY: takes no arguments and always returns an element.
        Self::with_timeout(unsafe { AXUIElement::new_system_wide() })
    }

    /// What a click at this point would hit, in mouse coordinates.
    pub fn at((x, y): (i32, i32)) -> Option<Self> {
        let mut found: *const AXUIElement = ptr::null();

        // SAFETY: `found` is a valid place for macOS to write the result.
        let error = unsafe {
            Self::whole_system().0.copy_element_at_position(x as f32, y as f32, NonNull::from(&mut found))
        };
        if error != AXError::Success {
            return None;
        }

        // SAFETY: on success macOS gives us an element that we must release, which CFRetained does.
        NonNull::new(found.cast_mut()).map(|found| Self::with_timeout(unsafe { CFRetained::from_raw(found) }))
    }

    /// The app this belongs to. Parts of a web page can come from a helper program, so this goes up
    /// through the parents instead of asking for the element's own program.
    pub fn owner(&self) -> Option<Self> {
        let mut element = self.clone();
        for _ in 0..MAX_PARENTS {
            if element.text("AXRole").as_deref() == Some("AXApplication") {
                return Some(element);
            }
            element = element.element("AXParent")?;
        }

        None
    }

    fn with_timeout(element: CFRetained<AXUIElement>) -> Self {
        // SAFETY: the element is valid; if this fails, the default timeout stays.
        unsafe { element.set_messaging_timeout(TIMEOUT_SECONDS) };

        Self(element)
    }

    /// Reads one attribute, or `None` if the app doesn't provide it.
    fn attribute(&self, name: &str) -> Option<CFRetained<CFType>> {
        let mut value: *const CFType = ptr::null();

        // SAFETY: `value` is a valid place for macOS to write the result.
        let error = unsafe {
            self.0
                .copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut value))
        };

        if error != AXError::Success {
            return None;
        }

        // SAFETY: on success macOS gives us a value that we must release, which CFRetained does.
        NonNull::new(value.cast_mut()).map(|value| unsafe { CFRetained::from_raw(value) })
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let value = self.attribute(name)?;

        value.downcast_ref::<CFString>().map(|text| text.to_string())
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        let value = self.attribute(name)?;

        value.downcast_ref::<CFBoolean>().map(|flag| flag.as_bool())
    }

    /// Changes a setting. Returns whether the app says it worked.
    pub fn set_flag(&self, name: &str, on: bool) -> bool {
        // SAFETY: the element is valid, and a CFBoolean is what these settings hold.
        let error = unsafe {
            self.0
                .set_attribute_value(&CFString::from_str(name), CFBoolean::new(on))
        };

        error == AXError::Success
    }

    /// Presses a button or menu item without using the mouse. Returns whether the app says it worked.
    pub fn press(&self) -> bool {
        // SAFETY: the element is valid, and apps ignore actions they don't know.
        let error = unsafe { self.0.perform_action(&CFString::from_str("AXPress")) };

        error == AXError::Success
    }

    /// The number macOS gives the running program this belongs to.
    pub fn pid(&self) -> Option<i32> {
        let mut pid = 0;
        // SAFETY: `pid` is a valid place for macOS to write the result.
        let error = unsafe { self.0.pid(NonNull::from(&mut pid)) };

        (error == AXError::Success).then_some(pid)
    }

    pub fn element(&self, name: &str) -> Option<AxElement> {
        let element = self.attribute(name)?.downcast::<AXUIElement>().ok()?;

        Some(Self::with_timeout(element))
    }

    pub fn children(&self) -> Vec<AxElement> {
        let Some(array) = self
            .attribute("AXChildren")
            .and_then(|value| value.downcast::<CFArray>().ok())
        else {
            return Vec::new();
        };

        // SAFETY: Accessibility arrays hold Core Foundation objects; each one's type is checked below.
        let array = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(array) };

        array
            .iter()
            .filter_map(|child| child.downcast::<AXUIElement>().ok())
            .map(AxElement)
            .collect()
    }

    pub fn frame(&self) -> Option<Frame> {
        let mut point = CGPoint { x: 0.0, y: 0.0 };
        let mut size = CGSize { width: 0.0, height: 0.0 };

        let position = self.attribute("AXPosition")?.downcast::<AXValue>().ok()?;
        let extent = self.attribute("AXSize")?.downcast::<AXValue>().ok()?;

        // SAFETY: each pointer matches the type asked for, and macOS returns false on a mismatch.
        let ok = unsafe {
            position.value(AXValueType::CGPoint, NonNull::from(&mut point).cast())
                && extent.value(AXValueType::CGSize, NonNull::from(&mut size).cast())
        };

        ok.then_some(Frame {
            x: point.x,
            y: point.y,
            width: size.width,
            height: size.height,
        })
    }
}
