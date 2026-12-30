//! Use a `dark` class on the root for dark tokens. Append application CSS last.
//! Adapted from shadcn/ui, Copyright (c) 2023 shadcn. See [LICENSE].
pub const LICENSE: &str = include_str!("licenses/shadcn-MIT.txt");
pub const TOKENS: &str = include_str!("theme.css");
pub const COMPONENTS: &str = include_str!("components.css");
pub fn stylesheet(overrides: &str) -> String {
    [TOKENS, COMPONENTS, overrides].concat()
}

mod model;
pub use model::*;
