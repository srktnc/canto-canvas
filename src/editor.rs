//! Unicode document model and native editor view. Public positions are UTF-8 byte offsets.
pub use crate::typography::paragraph::RichEditor;
pub use canto_editor::Document;
mod view;
pub use view::{Editor, Highlighter, Span, rust_syntax};

#[cfg(feature = "code")]
mod analysis;
#[cfg(feature = "code")]
pub use analysis::{Analysis, Language, Section};

#[cfg(feature = "code")]
mod workspace;
#[cfg(feature = "code")]
pub use workspace::{FileItem, SourceFile, Workspace};
