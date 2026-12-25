//! Notices when someone is stuck and phrases a dry remark about it.
//!
//! No I/O and no platform code: everything outside comes in through [`ports`].

pub mod adapters;
pub mod domain;
pub mod engine;
pub mod ports;
