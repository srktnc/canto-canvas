//! Canto compiler entry points, compiled identity and shared vocabulary.
pub use canto_codegen::{Bindings, Generated};
pub use canto_parser::{Backend, LoopKey, RowTypes, live_component, loop_keys, metadata};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
mod identity;
pub use identity::*;
pub mod vocabulary;

/// Expanded template with the compiler's Rust emission entry point.
#[derive(Default)]
pub struct Template(canto_parser::Template);
impl Template {
    pub fn props(&self) -> &BTreeMap<String, String> {
        self.0.props()
    }
    pub fn rows(&self) -> &RowTypes {
        self.0.rows()
    }
    pub fn css(&self) -> &str {
        self.0.css()
    }
    pub fn dark(&self) -> Option<bool> {
        self.0.dark()
    }
    pub fn generate_with<B: Backend>(
        self,
        xml: String,
        bindings: &Bindings,
    ) -> Result<Generated, String> {
        canto_codegen::generate_with::<B>(self.0, xml, bindings)
    }
    pub fn generate<B: Backend>(self, xml: String) -> Result<Generated, String> {
        canto_codegen::generate::<B>(self.0, xml)
    }
}
/// Compile a single self-contained template held in memory.
pub fn compile<B: Backend>(view: &str, css: &str) -> Result<Generated, String> {
    let (doc, xml) = expand::<B>(view, css)?;
    doc.generate::<B>(xml)
}

pub fn expand<B: Backend>(view: &str, css: &str) -> Result<(Template, String), String> {
    canto_parser::expand::<B>(view, css).map(|(t, x)| (Template(t), x))
}
/// Compile a file against an alternate stylesheet without touching the source.
pub fn compile_with_style<B: Backend>(view: &Path, css: String) -> Result<Generated, String> {
    let (t, xml) = canto_parser::expand_with_style::<B>(view, css)?;
    canto_codegen::generate::<B>(t, xml)
}
/// Resolve includes from an explicit in-memory set only.
pub fn expand_sources<B: Backend>(
    entry: &Path,
    css: String,
    sources: BTreeMap<PathBuf, String>,
) -> Result<(Template, String), String> {
    canto_parser::expand_sources::<B>(entry, css, sources).map(|(t, x)| (Template(t), x))
}
pub fn expand_file<B: Backend>(view: &Path, style: &Path) -> Result<(Template, String), String> {
    canto_parser::expand_file::<B>(view, style).map(|(t, x)| (Template(t), x))
}
/// Resolve includes relative to each containing .ui file.
pub fn compile_file<B: Backend>(view: &Path, style: &Path) -> Result<Generated, String> {
    let (doc, xml) = expand_file::<B>(view, style)?;
    doc.generate::<B>(xml)
}
/// Build-script entry point. Returns every source path for Cargo's dependency list.
pub fn compile_to<B: Backend>(
    view: &Path,
    style: &Path,
    output: &Path,
) -> Result<Vec<PathBuf>, String> {
    let generated = compile_file::<B>(view, style)?;
    if output.exists()
        && generated
            .dependencies
            .iter()
            .any(|p| p.canonicalize().ok() == output.canonicalize().ok())
    {
        return Err("output would overwrite an input file".into());
    }
    fs::write(output, generated.rust).map_err(|e| e.to_string())?;
    Ok(generated.dependencies)
}

#[cfg(test)]
mod tests {
    use super::*;
    use roxmltree::{Document, Node};

    // The emitter can run without a CSS engine, fonts, windows or a GPU.
    struct Bare;
    impl Backend for Bare {
        fn scoped(_: &str, _: usize) -> Result<String, String> {
            Err("this host does not support scoped styles".into())
        }
        fn theme(_: &str, _: &str) -> Result<(bool, String), String> {
            Err("this host does not support themes".into())
        }
        fn structural(_: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn validate(
            doc: &Document<'_>,
            css: &str,
            _: Option<bool>,
        ) -> Result<(Self, usize), String> {
            if !css.is_empty() {
                return Err("unexpected stylesheet".into());
            }
            Ok((Self, doc.descendants().filter(Node::is_element).count()))
        }
        fn matching(&self, _: Node<'_, '_>) -> Vec<usize> {
            vec![]
        }
        fn generated(
            &self,
            _: Node<'_, '_>,
            _: bool,
        ) -> Result<Option<(Vec<usize>, String)>, String> {
            Ok(None)
        }
    }

    #[test]
    fn codegen_validates_object_fields_and_keys_without_a_window() {
        let source = "<Component><Prop name='books' type='rows' fields='key:String,title:String'/><Box><Text each='book in books' key='book.key' id='item'>{book.title}</Text></Box></Component>";
        let generated = compile::<Bare>(source, "").unwrap();
        assert!(generated.rust.contains("pub books: Vec<BooksRow>"));
        assert!(generated.rust.contains("local_book.title.to_string()"));
        assert!(compile::<Bare>(&source.replace("book.title", "book.missing"), "").is_err());
        assert!(compile::<Bare>(&source.replace("key:String", "key:i32"), "").is_err());
    }

    #[test]
    fn row_identity_and_property_corrections_are_standalone() {
        let path = ["na:me", "🍐"];
        let id = row_id("edit", &path);
        assert_eq!(row_keys(&id, "edit").unwrap(), path);
        assert!(validate_row_keys(path.into_iter()).is_ok());
        assert!(validate_row_keys(["a", "a"].into_iter()).is_err());
        assert_eq!(
            vocabulary::suggest_property("border-raduis"),
            Some("border-radius")
        );
        assert_eq!(vocabulary::suggest_property("--border-raduis"), None);
    }
}
