//! Native Canto UI applications can import [`prelude`] and use the host adapters
//! here. For window-independent work use the same underlying types directly.
//!
//! ```
//! use canto_ui::{Rect, paint, render};
//! let bounds: paint::Rect = Rect::new(0., 0., 10., 20.);
//! assert_eq!(bounds.center(), (5., 10.));
//! assert!(render::Boxes::default().is_empty());
//! ```
pub use canto_animation as animation;
pub use canto_compositor as compositor;
pub use canto_core::Rect;
pub use canto_events as events;
pub use canto_gpu as gpu;
pub use canto_render as render;
pub use canto_runtime as runtime;
pub use canto_text as text;
pub use canto_theme as theme;
pub mod paint;
mod snapshot;
pub mod window;
pub use snapshot::{AnimationExport, snapshot, snapshot_to};
pub mod choreography;
pub mod compiler;
mod css;
#[cfg(feature = "desktop")]
pub use canto_desktop as desktop;
#[cfg(feature = "editor")]
pub mod editor;
pub mod inspector;
mod keyframes;
mod layout;
pub mod live;
mod motion;
pub use canto_core::{reactive, virtual_list};
pub mod shader;
mod style;
pub mod stylesheet;
mod typography;
pub mod ui;
mod values;
mod visual;
#[cfg(feature = "widgets")]
pub use canto_controls as widgets;

pub mod app;
pub mod application;
pub mod design;
#[cfg(feature = "desktop")]
pub use canto_desktop::panel;
pub use canto_input as input;
#[cfg(feature = "audio")]
pub mod player;
#[cfg(all(
    feature = "terminal",
    not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
))]
pub mod terminal;
/// Common types for declarative applications.
pub mod prelude {
    pub use crate::{
        app::App,
        application::{Component, KeyedList},
        reactive::{Signal, batch, computed, effect, signal},
        ui::{
            Action, Pointer, Ui,
            events::{Event, EventKind, EventPhase, Events, Key, ModifiersState, NamedKey},
        },
    };
}

#[cfg(feature = "shadcn")]
pub use canto_shadcn as shadcn;
