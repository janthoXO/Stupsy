use std::ffi::c_void;

use core_foundation::base::{CFType, TCFType};
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::window::{
    copy_window_info, kCGNullWindowID, kCGWindowLayer, kCGWindowListExcludeDesktopElements,
    kCGWindowListOptionOnScreenOnly, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName,
    kCGWindowOwnerPID,
};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication};
use stupsy_core::domain::ActivitySnapshot;
use stupsy_core::ports::ActivitySensorPort;

/// Polls counters and lists that macOS gives to any process, so no permission is needed.
///
/// The price is that window titles are missing. They show up only if the user has granted Screen
/// Recording for some other reason; Stupsy never asks for it.
pub struct MacOsSensorAdapter;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state_id: i32, event_type: u32) -> f64;
    fn CGEventSourceCounterForEventType(state_id: i32, event_type: u32) -> u32;
}

const COMBINED_SESSION_STATE: i32 = 0;
const ANY_INPUT_EVENT: u32 = u32::MAX;
const KEY_DOWN_EVENT: u32 = 10;

impl ActivitySensorPort for MacOsSensorAdapter {
    fn sample(&self, now_ms: u64) -> Option<ActivitySnapshot> {
        // SAFETY: both functions take plain values and only read system state.
        let (idle, key_presses) = unsafe {
            (
                CGEventSourceSecondsSinceLastEventType(COMBINED_SESSION_STATE, ANY_INPUT_EVENT),
                CGEventSourceCounterForEventType(COMBINED_SESSION_STATE, KEY_DOWN_EVENT),
            )
        };
        let (app_name, window_id, window_title) = frontmost_window()?;
        Some(ActivitySnapshot {
            timestamp_ms: now_ms,
            app_name,
            window_id,
            window_title,
            idle_seconds: idle as u64,
            key_presses,
        })
    }
}

/// Owner, id and title of the frontmost normal window.
///
/// `NSWorkspace.frontmostApplication` would be simpler, but it only updates in processes that run
/// a main run loop.
fn frontmost_window() -> Option<(String, u64, String)> {
    let options = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    // Ordered front to back.
    let windows = copy_window_info(options, kCGNullWindowID)?;
    windows.iter().find_map(|window| {
        // SAFETY: the list is documented to hold dictionaries with CFString keys, and the
        // key constants are valid for the life of the process.
        let (window, keys) = unsafe {
            (
                CFDictionary::<*const c_void, *const c_void>::wrap_under_get_rule((*window).cast()),
                (
                    kCGWindowLayer,
                    kCGWindowOwnerPID,
                    kCGWindowOwnerName,
                    kCGWindowNumber,
                    kCGWindowName,
                ),
            )
        };
        let (layer, pid, owner, number, name) = keys;
        if get_number(&window, layer)? != 0 {
            return None; // menu bar, overlays, desktop buddies
        }
        // System helpers such as WindowManager own layer-0 windows too, but only real apps have
        // the regular activation policy.
        let pid = get_number(&window, pid)?.try_into().ok()?;
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
            return None;
        }
        Some((
            get_string(&window, owner)?,
            get_number(&window, number)?.try_into().ok()?,
            get_string(&window, name).unwrap_or_default(),
        ))
    })
}

type WindowInfo = CFDictionary<*const c_void, *const c_void>;

fn get(window: &WindowInfo, key: CFStringRef) -> Option<CFType> {
    let value = window.find(key.cast::<c_void>())?;
    // SAFETY: values of a window dictionary are CoreFoundation objects owned by it.
    Some(unsafe { CFType::wrap_under_get_rule((*value).cast()) })
}

fn get_number(window: &WindowInfo, key: CFStringRef) -> Option<i64> {
    get(window, key)?.downcast::<CFNumber>()?.to_i64()
}

fn get_string(window: &WindowInfo, key: CFStringRef) -> Option<String> {
    Some(get(window, key)?.downcast::<CFString>()?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a logged-in desktop with an open window: `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn prints_a_real_sample() {
        println!("{:#?}", MacOsSensorAdapter.sample(0).expect("a window"));
    }
}
