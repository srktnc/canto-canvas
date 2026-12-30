//! Unicode document model and native editor view. Public positions are UTF-8 byte offsets.
pub use crate::typography::paragraph::RichEditor;
pub use canto_editor::Document;
use canto_editor_view as view;
pub use view::{Editor, Highlighter, Span, rust_syntax};

#[cfg(feature = "code")]
pub use canto_syntax::{Analysis, Language, Section};

#[cfg(feature = "code")]
mod workspace;
#[cfg(feature = "code")]
pub use workspace::{FileItem, SourceFile, Workspace};
