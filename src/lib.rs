//! Canto Canvas — native Rust UI experiments.
pub mod paint;
mod snapshot;
pub mod window;
pub use snapshot::{AnimationExport, snapshot, snapshot_to};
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
pub use canto_core::{reactive, virtual_list};
pub mod shader;
mod style;
pub mod stylesheet;
mod typography;
pub mod ui;
mod values;
mod visual;
pub mod widgets;

pub mod app;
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
