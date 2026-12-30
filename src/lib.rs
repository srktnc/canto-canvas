//! Public Canto facade. The retained engine lives in `canto-ui`.
pub use canto_ui::*;

/// UI compilation and the bundled example catalog.
pub mod compiler {
    pub use canto_ui::compiler::*;
    pub mod recipes;
}
