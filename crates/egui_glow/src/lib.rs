//! [`egui`] bindings for [`glow`](https://github.com/grovesNL/glow).
//!
//! The main type you want to look at is [`Painter`].
//!
//! If you are writing an app, you may want to look at [`eframe`](https://docs.rs/eframe) instead.
//!
//! ## Feature flags
#![cfg_attr(feature = "document-features", doc = document_features::document_features!())]
//!

#![expect(clippy::undocumented_unsafe_blocks)]

pub mod painter;
pub use glow;
pub use painter::{CallbackFn, Painter, PainterError};
mod misc_util;
mod shader_version;
mod vao;

pub use shader_version::ShaderVersion;

#[cfg(feature = "winit")]
pub mod winit;
#[cfg(feature = "winit")]
pub use winit::*;

/// Check for OpenGL error and report it using `log::error`.
///
/// Only active in debug builds!
///
/// ``` no_run
/// # let glow_context = todo!();
/// use egui_glow::check_for_gl_error;
/// check_for_gl_error!(glow_context);
/// check_for_gl_error!(glow_context, "during painting");
/// ```
#[macro_export]
macro_rules! check_for_gl_error {
    ($gl: expr) => {{
        if cfg!(debug_assertions) {
            $crate::check_for_gl_error_impl($gl, file!(), line!(), "")
        }
    }};
    ($gl: expr, $context: literal) => {{
        if cfg!(debug_assertions) {
            $crate::check_for_gl_error_impl($gl, file!(), line!(), $context)
        }
    }};
}

/// Check for OpenGL error and report it using `log::error`.
///
/// WARNING: slow! Only use during setup!
///
/// ``` no_run
/// # let glow_context = todo!();
/// use egui_glow::check_for_gl_error_even_in_release;
/// check_for_gl_error_even_in_release!(glow_context);
/// check_for_gl_error_even_in_release!(glow_context, "during painting");
/// ```
#[macro_export]
macro_rules! check_for_gl_error_even_in_release {
    ($gl: expr) => {{ $crate::check_for_gl_error_impl($gl, file!(), line!(), "") }};
    ($gl: expr, $context: literal) => {{ $crate::check_for_gl_error_impl($gl, file!(), line!(), $context) }};
}

#[doc(hidden)]
pub fn check_for_gl_error_impl(gl: &glow::Context, file: &str, line: u32, context: &str) {
    use glow::HasContext as _;
    #[expect(unsafe_code)]
    let error_code = unsafe { gl.get_error() };
    if error_code != glow::NO_ERROR {
        let error_str = match error_code {
            glow::INVALID_ENUM => "GL_INVALID_ENUM",
            glow::INVALID_VALUE => "GL_INVALID_VALUE",
            glow::INVALID_OPERATION => "GL_INVALID_OPERATION",
            glow::STACK_OVERFLOW => "GL_STACK_OVERFLOW",
            glow::STACK_UNDERFLOW => "GL_STACK_UNDERFLOW",
            glow::OUT_OF_MEMORY => "GL_OUT_OF_MEMORY",
            glow::INVALID_FRAMEBUFFER_OPERATION => "GL_INVALID_FRAMEBUFFER_OPERATION",
            glow::CONTEXT_LOST => "GL_CONTEXT_LOST",
            0x8031 => "GL_TABLE_TOO_LARGE1",
            0x9242 => "CONTEXT_LOST_WEBGL",
            _ => "<unknown>",
        };

        if context.is_empty() {
            log::error!(
                "GL error, at {file}:{line}: {error_str} (0x{error_code:X}). Please file a bug at https://github.com/emilk/egui/issues"
            );
        } else {
            log::error!(
                "GL error, at {file}:{line} ({context}): {error_str} (0x{error_code:X}). Please file a bug at https://github.com/emilk/egui/issues"
            );
        }
    }
}

/// Selects the level of hardware graphics acceleration.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HardwareAcceleration {
    /// Require graphics acceleration.
    Required,

    /// Prefer graphics acceleration, but fall back to software.
    Preferred,

    /// Do NOT use graphics acceleration.
    ///
    /// On some platforms (macOS) this is ignored and treated the same as [`Self::Preferred`].
    Off,
}

/// Mimic of [`glutin_winit::ApiPreference`], to avoid importing full crate.
///
/// This is only a subset of all possible API settings, as the minimal setting exposed in [`glutin_winit`].
/// For full documentation, see [`glutin::display::DisplayApiPreference`]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlutinApiPreference {
    /// Prefer using EGL backend. Newer api, but may have less support.
    ///
    /// Equivlent to [`glutin_winit::ApiPreference::PreferEgl`]
    /// Translates to [`glutin::display::DisplayApiPreference::EglThenGlx`]
    PreferEgl,

    /// Prefer GLX native backend, lacking new apis, but having better support.
    ///
    /// Equivlent to [`glutin_winit::ApiPreference::FallbackEgl`]
    /// Translates to [`glutin::display::DisplayApiPreference::GlxThenEgl`]
    #[default]
    FallbackEgl,
}

/// Configuration for using glow with eframe or the egui-glow winit feature.
#[derive(Clone)]
pub struct GlowConfiguration {
    /// Turn on vertical syncing, limiting the FPS to the display refresh rate.
    ///
    /// On Wayland, eframe always paces frames by the compositor's frame callbacks instead,
    /// so this has no effect there.
    ///
    /// Default: [true](prim@bool).
    #[cfg(not(target_arch = "wasm32"))]
    pub vsync: bool,

    /// Specify whether or not hardware acceleration is preferred, required, or not.
    ///
    /// Default: [`HardwareAcceleration::Preferred`].
    #[cfg(not(target_arch = "wasm32"))]
    pub hardware_acceleration: HardwareAcceleration,

    /// Needed for cross compiling for VirtualBox VMSVGA driver with OpenGL ES 2.0 and OpenGL 2.1 which doesn't support SRGB texture.
    /// See <https://github.com/emilk/egui/pull/1993>.
    ///
    /// For OpenGL ES 2.0: set this to [`ShaderVersion::Es100`] to solve blank texture problem (by using the "fallback shader").
    /// Default: [`Option::None`]
    pub shader_version: Option<ShaderVersion>,

    /// Specify if a Glow API prefrence is needed, allowing for more reliable use of EGL apis
    ///
    /// The justification for [`GlutinApiPreference::FallbackEgl`] over [`GlutinApiPreference::PreferEgl`] is at <https://github.com/emilk/egui/pull/2526#issuecomment-1400229576>.
    /// Default: [`GlutinApiPreference::FallbackEgl`]
    pub api_preference: GlutinApiPreference,
}

#[cfg_attr(target_arch = "wasm32", expect(clippy::derivable_impls))]
impl Default for GlowConfiguration {
    fn default() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            vsync: true,
            #[cfg(not(target_arch = "wasm32"))]
            hardware_acceleration: HardwareAcceleration::Preferred,
            shader_version: None,
            api_preference: GlutinApiPreference::FallbackEgl,
        }
    }
}

// Compile-time check that `GlowConfiguration` is `Send + Sync` on every target.
// Deliberately not a `#[test]`: tests never run on wasm, but `cargo check` does.
const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<GlowConfiguration>();
};
