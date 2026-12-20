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
//! `config.rs` and `shaders.rs` are always compiled, because what the context
//! asks for and what a frame tells the shaders are decisions that can be checked
//! on a build machine. Everything that needs a driver is Android only.

pub mod config;
// The GLSL and the uniforms a frame sets on it. Text and numbers, no driver, so
// the picture's own rules are tested here rather than on a phone.
pub mod shaders;

#[cfg(target_os = "android")]
pub mod buffer;
#[cfg(target_os = "android")]
pub mod device;
#[cfg(target_os = "android")]
pub mod egl;
#[cfg(target_os = "android")]
pub mod passes;
#[cfg(target_os = "android")]
pub mod pipeline;
#[cfg(target_os = "android")]
pub mod sampler;
#[cfg(target_os = "android")]
pub mod target;
#[cfg(target_os = "android")]
pub mod texture;

pub use config::GlConfig;
#[cfg(target_os = "android")]
pub use buffer::{Buffer, VertexArray};
#[cfg(target_os = "android")]
pub use device::{DriverInfo, GlBackend, GlError};
#[cfg(target_os = "android")]
pub use pipeline::Pipeline;
#[cfg(target_os = "android")]
pub use sampler::{Filter, Sampler, Wrap};
#[cfg(target_os = "android")]
pub use texture::{Format, Texture};
