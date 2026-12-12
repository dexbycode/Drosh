//! The OpenGL ES backend.
//!
//! Ghostty writes its renderer once and binds it to a graphics API through a
//! generic parameter; here the binding is a trait (`renderer::Backend`) and this
//! directory is the GL half of it. The split, file for file:
//!
//! | Ghostty | here |
//! |---|---|
//! | `src/renderer/OpenGL.zig` | `egl.rs`, `device.rs` |
//! | `src/renderer/opengl/Device.zig` | `device.rs` |
//! | `src/renderer/opengl/Target.zig` | `target.rs` |
//!
//! `config.rs` is always compiled, because what the context asks for is a
//! decision that can be tested on a build machine. Everything that needs a
//! driver is Android only.

pub mod config;

#[cfg(target_os = "android")]
pub mod device;
#[cfg(target_os = "android")]
pub mod egl;
#[cfg(target_os = "android")]
pub mod target;

pub use config::GlConfig;
#[cfg(target_os = "android")]
pub use device::{DriverInfo, GlBackend, GlError};
