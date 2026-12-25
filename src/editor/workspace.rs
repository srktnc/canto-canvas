//! Explicitly rooted text-only workspaces. No implicit directory scanning,
//! background saves, executable plugins or network resolution.
use super::Language;
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct FileItem {
    pub relative: PathBuf,
    pub directory: bool,
    pub bytes: u64,
}

/// A trusted user-selected directory. Each call lists exactly one level.
/// This is not an OS sandbox against hostile concurrent filesystem changes.
#[derive(Clone)]
pub struct Workspace {
    root: PathBuf,
}
impl Workspace {
    pub fn new(root: impl AsRef<Path>) -> io::Result<Self> {
        let root = root.as_ref().canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::other("select a directory"));
        }
        Ok(Self { root })
    }
    fn resolve(&self, relative: &Path) -> io::Result<PathBuf> {
        let mut path = self.root.clone();
        for c in relative.components() {
            let Component::Normal(name) = c else {
                return Err(io::Error::other("expected a relative workspace path"));
            };
            path.push(name);
            if fs::symlink_metadata(&path)?.is_symlink() {
                return Err(io::Error::other("symbolic links are not opened"));
            }
        }
        Ok(path)
    }
    pub fn list(&self, relative: impl AsRef<Path>) -> io::Result<Vec<FileItem>> {
        let relative = relative.as_ref();
        let mut result = vec![];
        for entry in fs::read_dir(self.resolve(relative)?)? {
            let entry = entry?;
            let ty = entry.file_type()?;
            if (!ty.is_file() && !ty.is_dir())
                || entry.file_name().to_string_lossy().starts_with('.')
            {
                continue;
            }
            result.push(FileItem {
                relative: relative.join(entry.file_name()),
                directory: ty.is_dir(),
                bytes: entry.metadata()?.len(),
            });
        }
        result.sort_by(|a, b| {
            b.directory
                .cmp(&a.directory)
                .then(a.relative.cmp(&b.relative))
        });
        Ok(result)
    }
    pub fn open(&self, relative: impl AsRef<Path>) -> io::Result<SourceFile> {
        let path = self.resolve(relative.as_ref())?;
        let raw = load(&path)?;
        let crlf = raw.contains("\r\n");
        let normalized = raw.replace("\r\n", "\n");
        if normalized.contains('\r')
            || crlf && raw.matches('\n').count() != raw.matches("\r\n").count()
        {
            return Err(io::Error::other("mixed or legacy line endings"));
        }
        Ok(SourceFile {
            path,
            relative: relative.as_ref().to_owned(),
            text: normalized,
            crlf,
        })
    }
}
fn load(path: &Path) -> io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return Err(io::Error::other("expected a UTF-8 file up to 8 MiB"));
    }
    let mut text = String::new();
    fs::File::open(path)?
        .take((MAX_BYTES + 1) as u64)
        .read_to_string(&mut text)?;
    if text.len() > MAX_BYTES || text.contains('\0') {
        return Err(io::Error::other("oversize or binary file"));
    }
    Ok(text)
}

/// Call save explicitly from the host's Save action. Concurrent changes cause
/// an error, and the text remains available in the editor for recovery.
pub struct SourceFile {
    path: PathBuf,
    relative: PathBuf,
    text: String,
    crlf: bool,
}
impl SourceFile {
    pub fn relative(&self) -> &Path {
        &self.relative
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn language(&self) -> Language {
        match self.path.extension().and_then(|o| o.to_str()) {
            Some("rs") => Language::Rust,
            Some("md" | "markdown") => Language::Markdown,
            _ => Language::Plain,
        }
    }
    fn encode(&self, text: &str) -> String {
        if self.crlf {
            text.replace('\n', "\r\n")
        } else {
            text.to_owned()
        }
    }
    pub fn save(&mut self, text: &str) -> io::Result<()> {
        if text == self.text {
            return Ok(());
        }
        if text.contains(['\0', '\r']) {
            return Err(io::Error::other("invalid source text"));
        }
        let encoded = self.encode(text);
        if encoded.len() > MAX_BYTES {
            return Err(io::Error::other("edit exceeds workspace byte limit"));
        }
        if self.path.canonicalize()? != self.path || load(&self.path)? != self.encode(&self.text) {
            return Err(io::Error::other("file changed on disk, save cancelled"));
        }
        let permissions = fs::metadata(&self.path)?.permissions();
        if permissions.readonly() {
            return Err(io::Error::other("read-only file"));
        }
        let tmp = self
            .path
            .with_file_name(format!(".canto-save-{}.tmp", std::process::id()));
        let file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
        let write = move |mut file: fs::File| -> io::Result<()> {
            file.set_permissions(permissions)?;
            file.write_all(encoded.as_bytes())?;
            file.sync_all()
        };
        if let Err(e) = write(file).and_then(|_| fs::rename(&tmp, &self.path)) {
            let _ = fs::remove_file(tmp);
            return Err(e);
        }
        self.text = text.into();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_listing_explicit_save_crlf_and_conflicts() {
        let root = std::env::temp_dir().join(format!("canto-workspace-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("sample.rs");
        fs::write(&file, "// a\r\n").unwrap();
        let w = Workspace::new(&root).unwrap();
        assert_eq!(w.list("").unwrap().len(), 1);
        assert!(w.open("../sample.rs").is_err());
        assert!(w.open(&file).is_err());
        #[cfg(unix)]
        {
            let link = root.join("alias");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert!(w.open("alias").is_err());
            fs::remove_file(link).unwrap();
        }
        let mut f = w.open("sample.rs").unwrap();
        assert_eq!(f.language(), Language::Rust);
        assert_eq!(f.text(), "// a\n");
        f.save("// b\n").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "// b\r\n");
        fs::write(&file, "// external").unwrap();
        assert!(f.save("other").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "// external");
        fs::remove_file(file).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
