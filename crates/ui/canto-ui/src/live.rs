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
    last: Option<(String, String, Option<bool>)>,
    component: bool,
}
impl LiveView {
    pub fn new(view: impl AsRef<Path>, style: impl AsRef<Path>) -> Self {
        Self {
            view: view.as_ref().to_owned(),
            style: style.as_ref().to_owned(),
            next: Instant::now(),
            last: None,
            component: false,
        }
    }
    /// Follow nested includes, named slots and scoped styles. The host
    /// supplies application data and routes actions by ID during live edits.
    pub fn component(view: impl AsRef<Path>, style: impl AsRef<Path>) -> Self {
        Self {
            component: true,
            ..Self::new(view, style)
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
        let src = if self.component {
            crate::compiler::live_component(&self.view, &self.style)?
        } else {
            (read(&self.view)?, read(&self.style)?, None)
        };
        if self.last.as_ref() == Some(&src) {
            return Ok(false);
        }
        let (view, style, dark) = &src;
        let mut replacement = Ui::parse(view, style)?;
        replacement.inherit_state(ui);
        if let Some(dark) = dark {
            replacement.set_dark(*dark)
        }
        validate(&mut replacement)?;
        self.last = Some(src);
        *ui = replacement;
        Ok(true)
    }
}

/// Poll explicit RJX and optional CSS paths. Failed builds and failed installs
/// leave the last accepted revision in place. The host controls activation.
pub struct LiveRjx {
    source: PathBuf,
    css: Option<PathBuf>,
    accepted: Option<(String, String)>,
    next: Instant,
}
impl LiveRjx {
    pub fn new(path: impl Into<PathBuf>, css: Option<PathBuf>) -> Self {
        Self {
            source: path.into(),
            css,
            accepted: None,
            next: Instant::now(),
        }
    }
    pub fn deadline(&self) -> Instant {
        self.next
    }
    pub fn poll(
        &mut self,
        now: Instant,
        install: impl FnOnce(crate::compiler::Generated) -> Result<(), String>,
    ) -> Result<bool, String> {
        if now < self.next {
            return Ok(false);
        }
        self.next = now + Duration::from_millis(300);
        let read = |p: &PathBuf| fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
        let input = (
            read(&self.source)?,
            self.css.as_ref().map(read).transpose()?.unwrap_or_default(),
        );
        if self.accepted.as_ref() == Some(&input) {
            return Ok(false);
        }
        let generated = crate::compiler::compile_rjx_styled(&input.0, &input.1)?;
        install(generated)?;
        self.accepted = Some(input);
        Ok(true)
    }
}
#[test]
fn rjx_reload_retries_after_invalid_source_or_host_rejection() {
    let dir = std::env::temp_dir().join(format!("canto-rjx-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("app.rjx");
    let css = dir.join("app.css");
    fs::write(&css, "").unwrap();
    let mut live = LiveRjx::new(&path, Some(css.clone()));
    let src = "component App {view {<span>Hi</span>}}";
    fs::write(&path, src).unwrap();
    assert!(live.poll(live.deadline(), |_| Ok(())).unwrap());
    fs::write(&path, "component App {").unwrap();
    assert!(live.poll(live.deadline(), |_| panic!()).is_err());
    fs::write(&path, src).unwrap();
    assert!(!live.poll(live.deadline(), |_| panic!()).unwrap());
    fs::write(&css, "Text { color: red }").unwrap();
    assert!(live.poll(live.deadline(), |_| Err("busy".into())).is_err());
    assert!(
        live.poll(live.deadline(), |g| {
            assert!(g.css.contains("red"));
            Ok(())
        })
        .unwrap()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn included_files_reload_and_keep_matching_control_state() {
        let dir = std::env::temp_dir().join(format!("canto-component-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let view = dir.join("main.ui");
        let child = dir.join("panel.ui");
        let css = dir.join("style.css");
        fs::write(&view, "<Component><Include src='panel.ui'/></Component>").unwrap();
        fs::write(
            &child,
            "<Box><Slider id='gain'/><Button id='pin'>Pin</Button></Box>",
        )
        .unwrap();
        fs::write(&css, "").unwrap();
        let mut live = LiveView::component(&view, &css);
        let mut ui = Ui::parse("<Box/>", "").unwrap();
        let mut apply =
            |ui: &mut Ui| live.poll(live.deadline(), ui, |new| new.try_layout(200., 200.));
        assert!(apply(&mut ui).unwrap());
        ui.get_mut("gain").unwrap().value = 0.7;
        ui.get_mut("pin").unwrap().checked = true;
        fs::write(
            &child,
            "<Box><Button id='pin'>Pinned</Button><Slider id='gain'/></Box>",
        )
        .unwrap();
        assert!(apply(&mut ui).unwrap());
        assert_eq!(ui.get("gain").unwrap().value, 0.7);
        assert!(ui.get("pin").unwrap().checked);
        assert_eq!(ui.get("pin").unwrap().text, "Pinned");
        fs::write(&child, "<Box><Slider id='pin'/></Box>").unwrap();
        assert!(apply(&mut ui).unwrap());
        assert!(!ui.get("pin").unwrap().checked);
        for file in [view, child, css] {
            fs::remove_file(file).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }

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
        assert!(
            apply(&mut ui).is_err(),
            "failed saves must not become the active revision"
        );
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
