//! Canto Canvas — native Rust UI experiments.
pub mod paint;
mod snapshot;
pub mod window;
pub use snapshot::snapshot;
pub mod choreography;
pub mod compiler;
mod css;
#[cfg(feature = "desktop")]
pub mod desktop;
pub mod editor;
pub mod inspector;
mod keyframes;
mod layout;
pub mod live;
mod motion;
pub mod reactive;
pub mod shader;
mod style;
pub mod stylesheet;
mod typography;
pub mod ui;
mod values;
pub mod virtual_list;
mod visual;
pub mod widgets;

pub mod application;
pub mod design;
pub mod input;
#[cfg(feature = "desktop")]
pub mod panel;
#[cfg(feature = "audio")]
pub mod player;
#[cfg(all(
    feature = "terminal",
    not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
))]
pub mod terminal;
