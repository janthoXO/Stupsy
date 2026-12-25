use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};

use stupsy_core::domain::ActivitySnapshot;
use stupsy_core::ports::ActivitySensorPort;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowTextW,
    GetWindowThreadProcessId, HWND_MESSAGE, MSG, RI_KEY_BREAK, WM_INPUT,
};
use windows_sys::w;

/// Windows has no system-wide key counter, so a thread keeps one. It counts presses and never
/// looks at which key it was.
static KEY_PRESSES: AtomicU32 = AtomicU32::new(0);

/// Reads the foreground window. None of this needs a permission or elevation.
pub struct WindowsSensorAdapter;

impl WindowsSensorAdapter {
    pub fn start() -> Self {
        std::thread::spawn(|| {
            if !count_key_presses() {
                eprintln!("stupsyd: cannot count key presses, so typing will not register as flow");
            }
        });
        Self
    }
}

impl ActivitySensorPort for WindowsSensorAdapter {
    fn sample(&self, now_ms: u64) -> Option<ActivitySnapshot> {
        // SAFETY: every pointer refers to a live local of the size passed along with it.
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null() {
                return None;
            }
            let mut title = [0u16; 512];
            let len = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);

            let mut last_input = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            let idle_ms = if GetLastInputInfo(&mut last_input) != 0 {
                GetTickCount().wrapping_sub(last_input.dwTime)
            } else {
                0
            };

            Some(ActivitySnapshot {
                timestamp_ms: now_ms,
                app_name: process_name(pid)?,
                window_id: window as usize as u64,
                window_title: String::from_utf16_lossy(&title[..len.max(0) as usize]),
                idle_seconds: u64::from(idle_ms / 1000),
                key_presses: KEY_PRESSES.load(Ordering::Relaxed),
            })
        }
    }
}

/// The executable's name without its extension, such as "Code" or "chrome".
fn process_name(pid: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: the handle is checked and closed, and `len` is the capacity of `path`.
    let ok = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        ok
    };
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&path[..len as usize]);
    Some(Path::new(&path).file_stem()?.to_str()?.to_string())
}

/// Counts raw keyboard input for as long as the process lives. Returns `false` if it cannot.
///
/// Raw input rather than a keyboard hook: a hook sits in the path of every key press, and
/// antivirus software takes it for a keylogger.
fn count_key_presses() -> bool {
    // SAFETY: the window and the message loop stay on this thread, and every pointer refers to a
    // live local of the size passed along with it.
    unsafe {
        let window = CreateWindowExW(
            0,
            w!("STATIC"),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        );
        if window.is_null() {
            return false;
        }
        let keyboard = RAWINPUTDEVICE {
            usUsagePage: 1, // generic desktop
            usUsage: 6,     // keyboard
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: window,
        };
        if RegisterRawInputDevices(&keyboard, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            return false;
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_INPUT {
                let mut input: RAWINPUT = std::mem::zeroed();
                let mut size = size_of::<RAWINPUT>() as u32;
                let read = GetRawInputData(
                    msg.lParam as HRAWINPUT,
                    RID_INPUT,
                    (&raw mut input).cast(),
                    &mut size,
                    size_of::<RAWINPUTHEADER>() as u32,
                );
                if read != u32::MAX
                    && input.header.dwType == RIM_TYPEKEYBOARD
                    && u32::from(input.data.keyboard.Flags) & RI_KEY_BREAK == 0
                {
                    KEY_PRESSES.fetch_add(1, Ordering::Relaxed);
                }
            }
            DispatchMessageW(&msg);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a logged-in desktop with an open window: `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn prints_a_real_sample() {
        println!(
            "{:#?}",
            WindowsSensorAdapter::start().sample(0).expect("a window")
        );
    }
}
