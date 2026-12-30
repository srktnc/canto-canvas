//! Public Canto facade. The retained engine lives in `canto-ui`.
#[cfg(not(feature = "ui"))]
pub use canto_core::{Rect, reactive, virtual_list};
#[cfg(feature = "docking")]
pub use canto_docking as docking;
#[cfg(all(feature = "render", not(feature = "ui")))]
pub use canto_render as render;
#[cfg(feature = "ui")]
pub use canto_ui::*;

/// UI compilation and the bundled example catalog.
#[cfg(feature = "ui")]
pub mod compiler {
    pub use canto_ui::compiler::*;
    pub mod recipes;
}
