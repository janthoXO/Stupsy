//! Everything around `stupsy_core` that touches the outside world.

pub mod adapters;
pub mod runtime;

/// Rust types generated from `proto/`.
pub mod proto {
    pub mod v1 {
        tonic::include_proto!("stupsy.v1");
    }
    pub mod helper {
        tonic::include_proto!("stupsy.helper.v1");
    }
}
