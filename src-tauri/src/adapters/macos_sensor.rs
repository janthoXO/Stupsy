use crate::domain::ActivitySnapshot;
use crate::ports::ActivitySensorPort;

/// Lightweight macOS activity sensor using CoreGraphics idle time and frontmost app/window metadata.
pub struct MacOsSensorAdapter;

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state_id: u32, event_type: u32) -> f64;
}

impl ActivitySensorPort for MacOsSensorAdapter {
    fn sample(&self, now_ms: u64) -> Option<ActivitySnapshot> {
        #[cfg(target_os = "macos")]
        {
            // kCGEventSourceStateCombinedSessionState = 0, kCGAnyInputEventType = u32::MAX
            let idle_secs = unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) };
            let idle_seconds = if idle_secs.is_finite() && idle_secs >= 0.0 {
                idle_secs as u64
            } else {
                0
            };

            let (app_name, window_title) = read_frontmost_window();
            if app_name.is_empty() {
                return None;
            }

            Some(ActivitySnapshot {
                timestamp_ms: now_ms,
                app_name,
                window_title,
                normalized_target: String::new(),
                idle_seconds,
            })
        }

        #[cfg(not(target_os = "macos"))]
        {
            let _ = now_ms;
            None
        }
    }
}

#[cfg(target_os = "macos")]
fn read_frontmost_window() -> (String, String) {
    // Lightweight AppleScript query: returns "AppName\tWindowTitle" (window title may be empty
    // if Accessibility permission has not been granted yet).
    let script = r#"
        tell application "System Events"
            set frontApp to first application process whose frontmost is true
            set appName to name of frontApp
            set winTitle to ""
            try
                set winTitle to name of front window of frontApp
            end try
            return appName & tab & winTitle
        end tell
    "#;

    let Ok(output) = std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .output()
    else {
        return (String::new(), String::new());
    };

    if !output.status.success() {
        return (String::new(), String::new());
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let trimmed = text.trim();
    if let Some((app, title)) = trimmed.split_once('\t') {
        (app.trim().to_string(), title.trim().to_string())
    } else {
        (trimmed.to_string(), String::new())
    }
}
