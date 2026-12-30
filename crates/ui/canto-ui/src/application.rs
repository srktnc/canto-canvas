//! Local application state. The host owns navigation, plugin lifetimes and
//! background work. No global registry, executor or window is required.
mod component;
pub use canto_runtime::{
    Context, History, KeyedList, Messages, Reply, Resource, ResourceState, Route, Router,
    load_settings, save_settings, validate_form,
};
pub use component::Component;
