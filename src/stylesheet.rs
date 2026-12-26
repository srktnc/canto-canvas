//! Local CSS entry points. Use with trusted project files. Only this loader
//! resolves disk paths. Ui::parse continues to accept in-memory text alone.
use crate::{css, ui::Ui};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// An unsupported declaration skipped by Ui::parse_tolerant. Locations are
/// one-based, relative to the stylesheet or the individual inline style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssWarning {
    pub line: u32,
    pub column: u32,
    pub property: String,
    pub message: String,
}

#[derive(Default)]
pub struct Stylesheet {
    css: String,
    fonts: HashMap<String, Vec<u8>>,
}
impl Stylesheet {
    /// Recursively resolve local @import statements and @font-face rules.
    /// Paths are relative to the stylesheet containing the declaration.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        Self::with_resolver(path, |file| {
            fs::read(file).map_err(|e| format!("{}: {e}", file.display()))
        })
    }
    /// Resolve assets from an application-owned bundle or virtual filesystem.
    /// The callback receives each source relative to the importing file.
    pub fn with_resolver(
        path: impl AsRef<Path>,
        read: impl Fn(&Path) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        let mut sheet = Self::default();
        sheet.append(path.as_ref(), &mut Vec::new(), &read)?;
        Ok(sheet)
    }
    pub fn parse(&self, xml: &str) -> Result<Ui, String> {
        let mut ui = Ui::parse(xml, &self.css)?;
        for (family, data) in &self.fonts {
            ui.register_font(family, data)?
        }
        Ok(ui)
    }
    pub fn css(&self) -> &str {
        &self.css
    }
    fn append(
        &mut self,
        path: &Path,
        ancestors: &mut Vec<PathBuf>,
        read: &impl Fn(&Path) -> Result<Vec<u8>, String>,
    ) -> Result<(), String> {
        let path = path.to_path_buf();
        if ancestors.len() >= 32 || ancestors.contains(&path) {
            return Err(format!(
                "cyclic or too deeply nested import {}",
                path.display()
            ));
        }
        let dir = path.parent().ok_or("expected stylesheet file")?;
        ancestors.push(path.clone());
        let source =
            String::from_utf8(read(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
        let parts = css::tokens(&source)?;
        let mut rest = parts.as_slice();
        while let Some((first, tail)) = rest.split_first() {
            match first.raw.as_str() {
                "@import" => {
                    let end = tail
                        .iter()
                        .position(|part| part.raw == ";")
                        .ok_or("unterminated @import")?;
                    let file = local_path(dir, &css::serialize(&tail[..end]))?;
                    self.append(&file, ancestors, read)?;
                    rest = &tail[end + 1..];
                }
                "@font-face" => {
                    let [body, tail @ ..] = css::trim(tail) else {
                        return Err("missing font descriptors".into());
                    };
                    if body.raw != "{" {
                        return Err("expected @font-face block".into());
                    }
                    let mut family = None;
                    let mut file = None;
                    for d in css::declarations(&body.children)? {
                        let value = css::serialize(&d.value);
                        match d.name.as_str() {
                            "font-family" => {
                                family = Some(value.trim_matches(['\'', '"']).to_owned())
                            }
                            "src" => file = Some(local_path(dir, &value)?),
                            _ => {
                                return Err(format!(
                                    "unsupported @font-face descriptor {}",
                                    d.name
                                ));
                            }
                        }
                    }
                    let name = family.ok_or("missing font-family")?;
                    let src = file.ok_or("missing font src")?;
                    let data = read(&src)?;
                    self.fonts.insert(name, data);
                    rest = tail;
                }
                _ => {
                    self.css
                        .push_str(&css::serialize(std::slice::from_ref(first)));
                    rest = tail;
                }
            }
        }
        self.css.push('\n');
        ancestors.pop();
        Ok(())
    }
}
fn local_path(base: &Path, v: &str) -> Result<PathBuf, String> {
    let mut p = cssparser::Parser::new(v);
    let path = p
        .expect_url_or_string()
        .map_err(|_| format!("expected a local CSS path in {v}"))?;
    p.expect_exhausted()
        .map_err(|_| format!("unsupported path qualifiers in {v}"))?;
    if path.is_empty() || path.contains(':') || path.starts_with('/') {
        return Err("expected relative path".into());
    }
    Ok(base.join(path.as_ref()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_imports_and_nested_font_paths() {
        let dir = std::env::temp_dir().join(format!("canto-style-{}", std::process::id()));
        fs::create_dir_all(dir.join("shared")).unwrap();
        let entry = dir.join("main.css");
        fs::write(&entry, "@import 'shared/theme.css'; Text{height: 24px}").unwrap();
        let child = dir.join("shared/theme.css");
        fs::write(&child,"@font-face{font-family:Test; src:url('face.ttf')} Text{font-family: Test; width:120px}").unwrap();
        let face = dir.join("shared/face.ttf");
        fs::write(&face, include_bytes!("../fonts/dmserifdisplay.ttf")).unwrap();
        let sheet = Stylesheet::load(&entry).unwrap();
        let mut ui = sheet.parse("<Box><Text>Hello</Text></Box>").unwrap();
        ui.try_layout(300., 120.).unwrap();
        let r = ui.elements()[1].bounds;
        assert_eq!((r.w, r.h), (120., 24.));
        fs::write(&child, "@import '../main.css';").unwrap();
        assert!(Stylesheet::load(entry).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
