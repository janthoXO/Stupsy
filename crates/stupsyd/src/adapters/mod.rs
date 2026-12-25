//! Platform and transport implementations. Supporting another platform means adding a sensor here
//! and, if it has an on-device model, a helper program (see `helper_model`).

pub mod files;
pub mod grpc;
pub mod helper_model;

#[cfg(target_os = "macos")]
mod macos_sensor;
#[cfg(windows)]
mod windows_sensor;

use stupsy_core::ports::ActivitySensorPort;

#[cfg(target_os = "macos")]
pub fn platform_sensor() -> Box<dyn ActivitySensorPort> {
    Box::new(macos_sensor::MacOsSensorAdapter)
}

#[cfg(windows)]
pub fn platform_sensor() -> Box<dyn ActivitySensorPort> {
    Box::new(windows_sensor::WindowsSensorAdapter::start())
}

#[cfg(not(any(target_os = "macos", windows)))]
compile_error!("no activity sensor for this platform: implement ActivitySensorPort in adapters/");
