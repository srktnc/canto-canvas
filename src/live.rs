//! Optional file reloading driven by the host event loop. No worker or watcher
//! survives the scene. Reject an incomplete save before replacing a working UI.
use crate::ui::Ui;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub struct LiveView {
    view: PathBuf,
    style: PathBuf,
    next: Instant,
    last: Option<(String, String)>,
}
impl LiveView {
    pub fn new(view: impl AsRef<Path>, style: impl AsRef<Path>) -> Self {
        Self {
            view: view.as_ref().to_owned(),
            style: style.as_ref().to_owned(),
            next: Instant::now(),
            last: None,
        }
    }
    pub fn deadline(&self) -> Instant {
        self.next
    }
    pub fn poll(
        &mut self,
        now: Instant,
        ui: &mut Ui,
        validate: impl FnOnce(&mut Ui) -> Result<(), String>,
    ) -> Result<bool, String> {
        if now < self.next {
            return Ok(false);
        }
        self.next = now + Duration::from_millis(300);
        let read = |p: &Path| fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
        let src = (read(&self.view)?, read(&self.style)?);
        if self.last.as_ref() == Some(&src) {
            return Ok(false);
        }
        let (view, style) = self.last.insert(src);
        let mut replacement = Ui::parse(view, style)?;
        validate(&mut replacement)?;
        *ui = replacement;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn broken_save_does_not_replace_the_last_valid_tree() {
        let dir = std::env::temp_dir().join(format!("canto-live-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let view = dir.join("example.ui");
        let css = dir.join("example.css");
        fs::write(&view, "<Text>first</Text>").unwrap();
        fs::write(&css, "Text{width:200px}").unwrap();
        let mut live = LiveView::new(&view, &css);
        let mut ui = Ui::parse("<Box/>", "").unwrap();
        let mut apply =
            |ui: &mut Ui| live.poll(live.deadline(), ui, |new| new.try_layout(100., 100.));
        assert!(apply(&mut ui).unwrap());
        assert!(!apply(&mut ui).unwrap());
        fs::write(&css, "Text{width:invalid}").unwrap();
        assert!(apply(&mut ui).is_err());
        assert_eq!(ui.elements()[0].text, "first");
        fs::write(&view, "<Text>second</Text>").unwrap();
        fs::write(&css, "Text{width:22px}").unwrap();
        assert!(apply(&mut ui).unwrap());
        assert_eq!(ui.elements()[0].text, "second");
        fs::remove_file(view).unwrap();
        fs::remove_file(css).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
