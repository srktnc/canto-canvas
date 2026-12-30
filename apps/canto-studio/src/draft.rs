//! A draft owns its preview, local text histories and validation errors.
//! Applying replaces one document state, canceling drops the whole draft.
use super::*;
use canto_canvas::editor::Span;

pub struct Draft {
    pub editors: [Editor; 2],
    pub tab: usize,
    selected_id: Option<String>,
    pub preview: Ui,
    pub error: Option<String>,
    pub review: Option<String>,
    candidate: Option<Project>,
    pub boards: Vec<[u16; 2]>,
}
fn highlight(_row: usize, line: &str) -> Vec<Span> {
    let start = line.len() - line.trim_start().len();
    let mut spans = Vec::new();
    let mut mark = |range, ink| {
        spans.push(Span {
            range,
            ink: Color::hex(ink),
            underline: false,
        })
    };
    if line.trim_start().starts_with('<') {
        if let Some(end) = line.find('>') {
            mark(start..end + 1, "c6aeff");
        }
        if let Some(i) = line.rfind("</")
            && i > start
        {
            mark(i..line.len(), "c6aeff")
        }
    } else if let Some(colon) = line.find(':') {
        if start < colon {
            mark(start..colon, "bda9fd")
        }
        if let Some(end) = line.rfind(';')
            && end > colon + 1
        {
            mark(colon + 1..end, "ffbf99")
        }
    } else if let Some(end) = line.find('{')
        && end > start
    {
        mark(start..end, "73ddc7");
    }
    spans
}

impl Draft {
    pub fn new(project: &Project) -> Result<Self, String> {
        let (xml, css) = project.source();
        let editors = [xml, css].map(|s| {
            let mut e = Editor::new(&s, true);
            e.line_numbers = true;
            e.highlight = Some(highlight);
            e
        });
        Ok(Self {
            editors,
            tab: 1,
            selected_id: None,
            preview: project.view()?,
            candidate: Some(project.clone()),
            boards: project.boards.clone(),
            error: None,
            review: None,
        })
    }

    pub(super) fn reveal(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        self.selected_id = Some(id.into());
        let xml = self.editors[0].document.text();
        let range = roxmltree::Document::parse(xml).ok().and_then(|doc| {
            doc.descendants()
                .find(|n| n.attribute("id") == Some(id))
                .map(|n| n.range())
        });
        if let Some(range) = range {
            self.editors[0].document.select(range);
            self.editors[0].reveal_caret();
        }
        let css = self.editors[1].document.text();
        let selector = format!("#{id}");
        if let Some((start, _)) = css
            .match_indices(&selector)
            .find(|(at, _)| css[at + selector.len()..].trim_start().starts_with('{'))
        {
            self.editors[1]
                .document
                .select(start..start + selector.len());
            self.editors[1].reveal_caret();
        }
    }
    fn refresh(&mut self, available_assets: usize) {
        self.review = None;
        let result = Project::from_sources(
            self.editors[0].document.text(),
            self.editors[1].document.text(),
        )
        .and_then(|p| {
            if p.layers
                .iter()
                .filter_map(|l| l.asset)
                .any(|i| i >= available_assets)
            {
                return Err("Import the referenced image in Design first".into());
            }
            let view = p.view()?;
            Ok((p, view))
        });
        match result {
            Ok((project, view)) => {
                self.preview = view;
                self.boards = project.boards.clone();
                self.candidate = Some(project);
                self.error = None;
            }
            Err(message) => {
                self.candidate = None;
                self.error = Some(message);
            }
        }
    }
}

impl Studio {
    pub fn begin_source(&mut self) {
        self.playing = None;
        self.drag = None;
        match Draft::new(&self.project) {
            Ok(mut draft) => {
                if let Some(el) = self.view.elements().get(self.selected + 1) {
                    draft.selected_id = Some(el.id.clone());
                }
                self.draft = Some(draft)
            }
            Err(e) => self.message = e,
        }
    }
    pub fn apply_source(&mut self) {
        if let Some(mut draft) = self.draft.take() {
            let Some(project) = draft.candidate.take() else {
                self.draft = Some(draft);
                return;
            };
            self.playing = None;
            self.checkpoint();
            let selected = draft.selected_id.as_ref().and_then(|id| {
                draft
                    .preview
                    .elements()
                    .iter()
                    .skip(1)
                    .position(|e| &e.id == id)
            });
            self.project = project;
            self.collapsed.clear();
            self.view = draft.preview;
            self.board_index %= self.project.boards.len();
            self.select(selected.unwrap_or(self.selected.min(self.project.layers.len() - 1)));
            self.scroll = 0;
            self.message = "Applied source changes. Undo restores the previous document.".into();
        }
    }
    pub fn draft_event(&mut self, c: &Canvas, w: &Window, event: &WindowEvent) {
        let Some(draft) = &mut self.draft else { return };
        if let WindowEvent::CursorMoved { position, .. } = event {
            let p = position.to_logical::<f32>(w.scale_factor());
            self.pointer = (p.x, p.y);
        }
        if let WindowEvent::MouseInput {
            state: ElementState::Pressed,
            button: MouseButton::Left,
            ..
        } = event
            && draft.error.is_none()
            && inside(self.board, self.pointer)
            && inside(self.viewport, self.pointer)
            && let Some(i) = draft.preview.inspect_at(
                (self.pointer.0 - self.board.x) / self.zoom,
                (self.pointer.1 - self.board.y) / self.zoom,
            )
            && i > 0
        {
            let id = draft.preview.elements()[i].id.clone();
            draft.reveal(&id);
            draft.editors[draft.tab].focus(w, true);
            return;
        }
        if let WindowEvent::KeyboardInput { event, .. } = event
            && event.state.is_pressed()
            && draft.tab == 1
            && self.mods.alt_key()
            && let Key::Named(key @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) = event.logical_key
        {
            let step = if self.mods.shift_key() { 10. } else { 1. };
            let step = if key == NamedKey::ArrowDown {
                -step
            } else {
                step
            };
            draft.step_css(step, self.assets.len());
            return;
        }
        if let WindowEvent::KeyboardInput { event, .. } = event
            && event.state.is_pressed()
            && matches!(event.logical_key, Key::Named(NamedKey::F6))
            && let Some(id) = &draft.selected_id
            && let Some(range) = source::next_value(
                draft.editors[1].document.text(),
                id,
                draft.editors[1].document.selection().end,
            )
        {
            if draft.tab != 1 {
                draft.editors[0].focus(w, false);
            }
            draft.tab = 1;
            let css = &mut draft.editors[1];
            css.document.select(range);
            css.reveal_caret();
            css.focus(w, true);
            return;
        }
        if let WindowEvent::KeyboardInput { event, .. } = event
            && event.state.is_pressed()
            && !event.repeat
            && matches!(event.logical_key, Key::Named(NamedKey::F7))
        {
            if draft.error.is_none()
                && let Some(id) = draft.caret_layer()
            {
                draft.selected_id = Some(id);
                draft.editors[draft.tab].focus(w, false);
                self.apply_source();
            }
            return;
        }
        let active = &mut draft.editors[draft.tab];
        if let WindowEvent::KeyboardInput { event, .. } = event
            && event.state.is_pressed()
        {
            match event.logical_key {
                Key::Named(NamedKey::Escape) => {
                    active.focus(w, false);
                    self.board_index %= self.project.boards.len();
                    self.draft = None;
                    self.playing = None;
                    return;
                }
                Key::Named(NamedKey::Enter) if self.mods.super_key() || self.mods.control_key() => {
                    active.focus(w, false);
                    self.apply_source();
                    return;
                }
                _ => (),
            }
        }
        let rev = active.document.revision();
        if let WindowEvent::ModifiersChanged(m) = event {
            self.mods = m.state()
        }
        if active.event(c, w, event) {
            if active.focused() {
                active.synchronize_ime(w)
            }
            if rev != active.document.revision() {
                draft.refresh(self.assets.len())
            }
            return;
        }
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.pointer = (p.x, p.y);
                let button = self.targets.iter().any(|(r, _)| inside(*r, self.pointer));
                w.set_cursor(if button {
                    winit::window::CursorIcon::Pointer
                } else {
                    winit::window::CursorIcon::Default
                });
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let Some((_, tool)) = self
                    .targets
                    .iter()
                    .rev()
                    .find(|(r, _)| inside(*r, self.pointer))
                else {
                    return;
                };
                match tool {
                    Tool::Tab(i) => draft.tab = *i,
                    Tool::Apply => self.apply_source(),
                    Tool::Cancel => {
                        self.board_index %= self.project.boards.len();
                        self.draft = None;
                        self.playing = None;
                    }
                    Tool::Play => self.start(),
                    Tool::Size => self.board_index = (self.board_index + 1) % draft.boards.len(),
                    _ => (),
                }
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canto_canvas::editor::Document;
    #[test]
    fn drafts_are_atomic_and_keep_last_good_preview() {
        let mut s = Studio::new();
        s.begin_source();
        let draft = s.draft.as_mut().unwrap();
        let css = draft.editors[1]
            .document
            .text()
            .replace("opacity: 1;", "opacity: 0.5;");
        draft.editors[1].document = Document::new(&css, true);
        draft.refresh(0);
        assert_eq!(draft.preview.computed(1)["opacity"], "0.5");
        draft.editors[1].document = Document::new("invalid", true);
        draft.refresh(0);
        assert_eq!(draft.preview.computed(1)["opacity"], "0.5");
        assert!(draft.error.is_some());
        s.apply_source();
        assert!(s.draft.is_some());
        assert!(s.undo.is_empty());
        assert_eq!(s.project.layers[0].opacity, 1.);
        let draft = s.draft.as_mut().unwrap();
        draft.editors[1].document = Document::new(&css, true);
        draft.refresh(0);
        s.apply_source();
        assert!(s.draft.is_none());
        assert_eq!(s.project.layers[0].opacity, 0.5);
        s.restore(true);
        assert_eq!(s.project.layers[0].opacity, 1.);
    }
}

#[test]
fn source_reordering_keeps_selection_by_id() {
    let mut studio = Studio::new();
    studio.begin_source();
    let draft = studio.draft.as_mut().unwrap();
    draft.reveal("layer1");
    assert_eq!(draft.editors[1].document.selected_text(), "#layer1");
    assert!(
        draft.editors[0]
            .document
            .selected_text()
            .contains("id=\"layer1\"")
    );
    let mut lines: Vec<_> = draft.editors[0].document.text().lines().collect();
    lines.swap(1, 2);
    let xml = lines.join("\n");
    draft.editors[0].document = canto_canvas::editor::Document::new(&xml, true);
    draft.refresh(0);
    assert!(draft.error.is_none(), "{:?}", draft.error);
    studio.apply_source();
    assert_eq!(studio.selected, 0);
    assert_eq!(studio.project.layers[0].id.as_deref(), Some("layer1"));
}

impl Draft {
    /// Identify the layer below the caret in either valid Studio buffer.
    fn caret_layer(&self) -> Option<String> {
        let doc = &self.editors[self.tab].document;
        let at = doc.selection().start;
        let text = doc.text();
        if self.tab == 0 {
            let tree = roxmltree::Document::parse(text).ok()?;
            tree.root_element()
                .children()
                .find(|n| n.is_element() && n.range().contains(&at))?
                .attribute("id")
                .map(str::to_owned)
        } else {
            source::layer_at(text, at)
        }
    }
}

#[test]
fn probe_293_roundtrip() {
    let mut studio = Studio::new();
    studio.begin_source();
    let draft = studio.draft.as_mut().unwrap();
    draft.reveal("layer2");
    for tab in 0..2 {
        draft.tab = tab;
        assert_eq!(draft.caret_layer().as_deref(), Some("layer2"));
    }
    super::authoring::measure(293, "resolve_css_caret", || draft.caret_layer());
    draft.selected_id = draft.caret_layer();
    studio.apply_source();
    assert_eq!(studio.selected, 2);
}

impl Draft {
    fn step_css(&mut self, delta: f32, assets: usize) {
        let d = &mut self.editors[1].document;
        let value = d.selected_text();
        let unit = if value.ends_with("px") {
            "px"
        } else if value.ends_with('%') {
            "%"
        } else {
            ""
        };
        let Ok(n) = value[..value.len() - unit.len()].parse::<f32>() else {
            return;
        };
        if !n.is_finite() {
            return;
        }
        let replacement = format!("{}{unit}", ((n + delta) * 100.).round() / 100.);
        let start = d.selection().start;
        d.insert(&replacement);
        d.select(start..start + replacement.len());
        self.refresh(assets);
    }
}
#[test]
fn probe_371_css_step() {
    let mut d = Draft::new(&Project::default()).unwrap();
    let src = &mut d.editors[1].document;
    let i = src.text().find("border-radius: ").unwrap() + "border-radius: ".len();
    let n = src.text()[i..].find(';').unwrap();
    let old = src.text()[i..i + n - 2].parse::<f32>().unwrap();
    src.select(i..i + n);
    d.step_css(1., 0);
    assert_eq!(
        d.editors[1].document.selected_text(),
        format!("{}px", old + 1.)
    );
    assert!(d.error.is_none(), "{:?}", d.error);
    super::authoring::measure(371, "css_step_preview", || d.step_css(1., 0));
}
