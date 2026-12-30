//! Canto Studio: a small visual editor built on the same renderer as its exports.
mod assist;
mod authoring;
mod binding;
use binding::{Binding, Kind};
mod design;
mod draft;
mod layout;
mod material;
mod panels;
mod plugins;
mod profile;
mod project;
mod source;
mod style;
use canto_canvas::{
    desktop::FileDialog,
    editor::Editor,
    paint::*,
    snapshot,
    ui::Ui,
    window::{self, Gpu, Scene},
};
use design::{Arrange, Checkpoint};
use project::*;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key, ModifiersState, NamedKey},
    window::Window,
};

#[derive(Clone, Copy, Debug)]
enum Tool {
    Select(usize),
    Inspector(usize),
    Bind(Kind),
    SetBinding(bool),
    Library,
    Group,
    Ungroup,
    PickGroup(u32),
    FoldGroup(u32),
    InsertGroup(u32),
    InsertAsset(usize),
    Stack(bool),
    Snap,
    Unit(usize),
    Board(usize),
    AddBoard,
    RemoveBoard,
    Dimension(usize),
    Node(usize),
    Shape(usize),
    ChangeNodes(bool),
    Gradient,
    StopCount(bool),
    Font(bool),
    Weight(f32),
    Stop(usize),
    Angle,
    Shadow(usize),
    ShadowField(usize),
    Curve(usize),
    Easing(Option<[f32; 4]>),
    Segment,
    Eye(usize),
    Marquee,
    Move,
    Pan,
    Zoom(i8),
    Arrange(Arrange),
    Gap,
    Resize,
    Add(bool),
    Color(usize),
    Field(usize),
    Seek,
    Play,
    Preview,
    Export,
    Open,
    Source,
    Apply,
    Cancel,
    Tab(usize),
    Duplicate,
    Delete,
    Undo,
    Redo,
    Keyframe,
    KeyAt(u16),
    Step(bool),
    Rate,
    Import,
    Reorder(bool),
    Size,
}
#[derive(Clone, Copy)]
struct Drag {
    tool: Tool,
    origin: (f32, f32),
    initial: Rect,
    value: f32,
}
struct Studio {
    project: Project,
    draft: Option<draft::Draft>,
    filename: String,
    view: Ui,
    assets: Vec<Vec<u8>>,
    selected: usize,
    selection: std::collections::BTreeSet<usize>,
    undo: Vec<Checkpoint>,
    redo: Vec<Checkpoint>,
    gap: f32,
    viewport: Rect,
    pan: (f32, f32),
    magnification: f32,
    dragged: bool,
    originals: Vec<(usize, Rect)>,
    pointer: (f32, f32),
    drag: Option<Drag>,
    targets: Vec<(Rect, Tool)>,
    board: Rect,
    zoom: f32,
    timeline: Rect,
    time: u16,
    playing: Option<Instant>,
    rate: f32,
    preview: bool,
    board_index: usize,
    inspector: usize,
    copied_style: Option<Layer>,
    library: bool,
    collapsed: std::collections::BTreeSet<u32>,
    snap: bool,
    guides: [Option<f32>; 2],
    curve: Rect,
    stop: usize,
    node: usize,
    binding_name: Editor,
    kind: Kind,
    editor: Editor,
    message: String,
    mods: ModifiersState,
    scroll: usize,
}
fn inside(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}
impl Tool {
    fn inserts(self) -> bool {
        matches!(
            self,
            Self::Add(_) | Self::InsertAsset(_) | Self::InsertGroup(_)
        )
    }
}
impl Studio {
    fn new() -> Self {
        let project = Project::default();
        Self {
            view: project.view().unwrap(),
            project,
            draft: None,
            filename: "Postcard.ui".into(),
            selected: 0,
            selection: [0].into(),
            gap: 12.,
            viewport: Rect::default(),
            pan: (0., 0.),
            magnification: 1.,
            dragged: false,
            originals: vec![],
            assets: vec![],
            undo: vec![],
            redo: vec![],
            pointer: (-1., -1.),
            drag: None,
            targets: vec![],
            board: Rect::default(),
            zoom: 1.,
            timeline: Rect::default(),
            time: 0,
            playing: None,
            rate: 1.,
            preview: false,
            board_index: 0,
            inspector: 0,
            copied_style: None,
            library: false,
            collapsed: Default::default(),
            snap: true,
            guides: [None; 2],
            curve: Rect::default(),
            stop: 0,
            node: 0,
            kind: Kind::Visible,
            binding_name: Editor::new("", false),
            editor: Editor::new("", false),
            message:
                "Shift-click to select   ·   G to group   ·   Scroll to zoom   ·   Alt-drag to pan"
                    .into(),
            mods: ModifiersState::empty(),
            scroll: 0,
        }
    }
    fn rebuild(&mut self) {
        self.sync_links();
        self.project.reflow();
        match self.project.view() {
            Ok(v) => self.view = v,
            Err(e) => self.message = e,
        }
    }
    fn start(&mut self) {
        self.playing = if self.playing.is_some() {
            None
        } else {
            Some(Instant::now() - Duration::from_secs_f32(self.time as f32 / (100. * self.rate)))
        };
    }
    fn load(&mut self, c: &mut Canvas, path: &Path) -> Result<(), String> {
        if !matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("png" | "svg" | "PNG" | "SVG")
        ) {
            let project = Project::read(path)?;
            let view = project.view()?;
            let assets = project.read_assets(path)?;
            // Validate all decodes before replacing a single live image.
            let mut ready = vec![];
            for bytes in &assets {
                if let Err(e) = c.load_image("studio-pending", bytes) {
                    for id in ready {
                        c.vg.delete_image(id)
                    }
                    return Err(e);
                }
                ready.push(c.image("studio-pending").unwrap());
            }
            for i in 0..self.assets.len() {
                if let Some(old) = c.image(&format!("asset{i}")) {
                    c.vg.delete_image(old)
                }
            }
            for (i, id) in ready.into_iter().enumerate() {
                c.register_image(&format!("asset{i}"), id)
            }
            self.filename = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .chars()
                .take(16)
                .collect();
            self.assets = assets;
            self.project = project;
            self.collapsed.clear();
            self.view = view;
            self.select(0);
            self.undo.clear();
            self.redo.clear();
            self.scroll = self.project.layers.len().saturating_sub(8);
            self.fit();
            self.time = 0;
            self.playing = None;
            self.preview = false;
            self.board_index = 0;
            self.library = false;
            self.inspector = 0;
            self.drag = None;
        } else {
            let id = self.assets.len();
            if id >= 128 || self.project.layers.len() >= 128 {
                return Err("Layer or asset limit reached".into());
            }
            let data = fs::read(path).map_err(|e| e.to_string())?;
            c.load_image(&format!("asset{id}"), &data)?;
            self.checkpoint();
            self.assets.push(data);
            let mut layer = Layer::new("Image", [192., 120., 256., 180.], COLORS[0]);
            layer.asset = Some(id);
            self.project.layers.push(layer);
            self.select(self.project.layers.len() - 1);
            self.rebuild();
        }
        self.message = "Loaded".into();
        Ok(())
    }
    fn export(&mut self, folder: &Path) -> Result<(), String> {
        let mut dst = folder.join("Postcard");
        for i in 2..=10000 {
            if !dst.exists() {
                break;
            }
            dst = folder.join(format!("Postcard-{i}"));
        }
        self.project.export(&dst, &self.assets)?;
        self.message = format!(
            "Saved {} in the selected folder",
            dst.file_name().unwrap().to_string_lossy()
        );
        Ok(())
    }
    fn click(&mut self, c: &mut Canvas, tool: Tool) {
        let mut bounds = self.project.layers[self.selected].bounds(self.time);
        if matches!(tool, Tool::Move) {
            let p = (
                (self.pointer.0 - self.board.x) / self.zoom,
                (self.pointer.1 - self.board.y) / self.zoom,
            );
            let hit = |i: usize| {
                !self.project.layers[i].hidden
                    && inside(self.project.layers[i].bounds(self.time), p)
            };
            let current = self.selection.iter().copied().rev().find(|&i| hit(i));
            let top = (0..self.project.layers.len()).rev().find(|&i| hit(i));
            if self.mods.shift_key() {
                if let Some(i) = top {
                    self.toggle(i)
                }
                return;
            }
            if current.is_none() {
                let Some(i) = top else { return };
                if let Some(&group) = self.project.layers[i].groups.first() {
                    self.pick_group(group);
                } else {
                    self.select(i);
                }
            }
            let i = self.selected;
            bounds = self.project.layers[i].bounds(self.time);
        }
        let i = self.selected;
        let count = self.project.layers.len();
        match tool {
            Tool::Bind(kind) => {
                self.kind = kind;
                return;
            }
            Tool::SetBinding(apply) => {
                self.set_binding(apply);
                return;
            }
            Tool::Inspector(index) => {
                self.inspector = index;
                return;
            }
            Tool::Library => {
                self.library = !self.library;
                self.scroll = 0;
                return;
            }
            Tool::Snap => {
                self.snap = !self.snap;
                return;
            }
            Tool::Stop(index) => {
                self.stop = index;
                return;
            }
            Tool::Board(index) => {
                self.board_index = index;
                self.fit();
                return;
            }
            Tool::FoldGroup(id) => {
                if !self.collapsed.insert(id) {
                    self.collapsed.remove(&id);
                }
                self.scroll = self.scroll.min(self.list_len().saturating_sub(1));
                return;
            }
            Tool::PickGroup(id) => {
                self.pick_group(id);
                return;
            }
            Tool::InsertGroup(id) => {
                self.playing = None;
                self.pick_group(id);
                self.duplicate();
                self.library = false;
                return;
            }
            Tool::Select(n) => {
                if self.mods.shift_key() {
                    self.toggle(n)
                } else {
                    self.select(n)
                }
                return;
            }
            Tool::Zoom(direction) => {
                match direction {
                    0 => self.fit(),
                    1 => self.zoom_at(self.viewport.center(), 1.2),
                    _ => self.zoom_at(self.viewport.center(), 1. / 1.2),
                }
                return;
            }
            Tool::Pan => {
                self.drag = Some(Drag {
                    tool,
                    origin: self.pointer,
                    initial: Rect::new(self.pan.0, self.pan.1, 0., 0.),
                    value: 0.,
                });
                return;
            }
            Tool::Rate => {
                self.rate = if self.rate == 1. {
                    2.
                } else if self.rate == 2. {
                    0.5
                } else {
                    1.
                };
                if self.playing.take().is_some() {
                    self.start()
                }
                return;
            }
            Tool::KeyAt(t) => {
                self.begin_key(t);
                return;
            }
            Tool::Step(forward) => {
                self.step_key(forward);
                return;
            }
            Tool::Source => {
                self.begin_source();
                return;
            }
            Tool::Play => {
                self.start();
                return;
            }
            Tool::Preview => {
                self.preview = !self.preview;
                self.fit();
                return;
            }
            Tool::Size => {
                self.cycle_board();
                return;
            }
            Tool::Open | Tool::Import => {
                let ext = if matches!(tool, Tool::Open) {
                    &["canto", "ui", "css", "rjx"][..]
                } else {
                    &["png", "svg"][..]
                };
                if let Some(path) = FileDialog::new().add_filter("Canto files", ext).pick_file()
                    && let Err(e) = self.load(c, &path)
                {
                    self.message = e
                }
                return;
            }
            Tool::Export => {
                if let Some(folder) = FileDialog::new().pick_folder()
                    && let Err(e) = self.export(&folder)
                {
                    self.message = e
                }
                return;
            }
            Tool::Undo | Tool::Redo => {
                self.restore(matches!(tool, Tool::Undo));
                return;
            }
            _ => (),
        }
        self.playing = None;
        match tool {
            Tool::Group => {
                self.group();
                return;
            }
            Tool::Ungroup => {
                self.ungroup();
                return;
            }
            Tool::Stack(column) => {
                self.stack(column);
                return;
            }
            Tool::Arrange(mode) => {
                self.arrange(mode);
                return;
            }
            Tool::Duplicate => {
                self.duplicate();
                return;
            }
            Tool::Delete => {
                self.remove_selection();
                return;
            }
            Tool::Reorder(up) => {
                self.reorder(up);
                return;
            }
            Tool::Field(_)
            | Tool::Seek
            | Tool::Move
            | Tool::Resize
            | Tool::Gap
            | Tool::Angle
            | Tool::ShadowField(_)
            | Tool::Dimension(_)
            | Tool::Curve(_)
            | Tool::Node(_) => {
                self.dragged = false;
                self.originals = self
                    .selection
                    .iter()
                    .map(|&j| (j, self.project.layers[j].bounds(self.time)))
                    .collect();
            }
            _ => self.checkpoint(),
        }
        let l = &mut self.project.layers[i];
        match tool {
            Tool::InsertAsset(a) => {
                if count >= 128 {
                    self.message = "128 layer limit".into();
                    return;
                }
                let mut layer = Layer::new("Image", [192., 120., 256., 180.], COLORS[0]);
                layer.asset = Some(a);
                self.project.layers.push(layer);
                self.select(count);
                self.library = false;
                self.scroll = 0;
            }
            Tool::Unit(n) => {
                let fixed = !l.pixels[n];
                for &id in &self.selection {
                    self.project.layers[id].pixels[n] = fixed;
                }
            }
            Tool::AddBoard => {
                if self.project.boards.len() < 8 {
                    let size = self.project.boards[self.board_index];
                    self.board_index = self.project.boards.len();
                    self.project.boards.push(size);
                    self.fit();
                }
            }
            Tool::RemoveBoard => {
                if self.board_index > 0 {
                    self.project.boards.remove(self.board_index);
                    self.board_index -= 1;
                    self.fit();
                }
            }
            Tool::Shape(n) => {
                l.radius = if n == 1 { l.w.max(l.h) } else { 0. };
                l.clip = match n {
                    2 => Some(style::TRIANGLE.into()),
                    3 => Some(style::DIAMOND.into()),
                    _ => None,
                };
                self.node = 0;
            }
            Tool::ChangeNodes(add) => {
                if let Some(mut points) = style::polygon(l) {
                    let i = self.node.min(points.len() - 1);
                    if add && points.len() < 128 {
                        let [x, y] = points[i];
                        let [u, v] = points[(i + 1) % points.len()];
                        points.insert(i + 1, [(x + u) / 2., (y + v) / 2.]);
                        self.node = i + 1;
                    } else if !add && points.len() > 3 {
                        points.remove(i);
                        self.node = i.min(points.len() - 1);
                    }
                    l.clip = Some(style::clip(&points));
                }
            }
            Tool::Font(_) | Tool::Weight(_) => {
                for &index in &self.selection {
                    let layer = &mut self.project.layers[index];
                    if layer.text.is_some() {
                        match tool {
                            Tool::Font(serif) => layer.serif = Some(serif),
                            Tool::Weight(weight) => layer.weight = weight,
                            _ => unreachable!(),
                        }
                    }
                }
            }
            Tool::StopCount(add) => {
                if let Some(mut g) = style::Gradient::parse(&l.color) {
                    self.stop = g.edit_count(self.stop, add);
                    l.color = g.css();
                }
            }
            Tool::Gradient => {
                if let Some(g) = style::Gradient::parse(&l.color) {
                    l.color = g.stops[self.stop.min(g.stops.len() - 1)]
                        .split_whitespace()
                        .next()
                        .unwrap()
                        .to_string();
                } else {
                    let first = if l.color.starts_with('#') {
                        &l.color
                    } else {
                        COLORS[0]
                    };
                    l.color = format!("linear-gradient(135deg, {first}, {})", COLORS[3]);
                }
                self.stop = 0;
            }
            Tool::Shadow(n) => {
                l.shadow = match n {
                    1 => Some("0 4px 12px #17152f55".into()),
                    2 => Some("0 12px 24px #17152f99".into()),
                    _ => None,
                }
            }
            Tool::Segment => {
                if l.segments.remove(&self.time).is_none()
                    && self.time < END
                    && l.keys.contains_key(&self.time)
                {
                    l.segments.insert(self.time, l.easing.unwrap_or(LINEAR));
                }
            }
            Tool::Easing(easing) => {
                for &j in &self.selection {
                    let layer = &mut self.project.layers[j];
                    if let Some(local) = layer.segments.get_mut(&self.time) {
                        *local = easing.unwrap_or(LINEAR)
                    } else if !layer.keys.is_empty() {
                        layer.easing = easing;
                    }
                }
            }
            Tool::Eye(n) => self.project.layers[n].hidden = !self.project.layers[n].hidden,
            Tool::Add(_) if count >= 128 => {
                self.message = "128 layer limit".into();
                return;
            }
            Tool::Add(is_text) => {
                self.project.layers.push(if is_text {
                    Layer::label("Text", [80., 90., 300., 62.], 36., "New text")
                } else {
                    Layer::new("Shape", [200., 120., 128., 100.], COLORS[4])
                });
                self.select(count);
                self.scroll = 0;
            }
            Tool::Color(n) => {
                if self.inspector == 1
                    && let Some(mut gradient) = style::Gradient::parse(&l.color)
                {
                    gradient.recolor(self.stop.min(gradient.stops.len() - 1), COLORS[n]);
                    l.color = gradient.css();
                } else {
                    for &j in &self.selection {
                        if self.project.layers[j].asset.is_none() {
                            self.project.layers[j].color = COLORS[n].into()
                        }
                    }
                }
            }
            Tool::Keyframe => {
                let remove = l.keys.contains_key(&self.time);
                for &id in &self.selection {
                    let layer = &mut self.project.layers[id];
                    if remove {
                        layer.keys.remove(&self.time);
                        layer.segments.remove(&self.time);
                        if layer.keys.is_empty() {
                            layer.easing = None;
                        }
                    } else {
                        let r = layer.bounds(self.time);
                        layer.keys.insert(self.time, (r.x, r.y));
                    }
                }
            }
            Tool::Field(_)
            | Tool::Seek
            | Tool::Move
            | Tool::Resize
            | Tool::Gap
            | Tool::Angle
            | Tool::ShadowField(_)
            | Tool::Dimension(_)
            | Tool::Curve(_)
            | Tool::Node(_) => {
                let value = match tool {
                    Tool::Gap => self.gap,
                    Tool::Node(index) => {
                        self.node = index;
                        0.
                    }
                    Tool::Dimension(axis) => self.project.boards[self.board_index][axis] as f32,
                    Tool::ShadowField(i) => style::shadow(l).map_or(0., |(dims, _)| dims[i]),
                    Tool::Angle => style::Gradient::parse(&l.color).map_or(0., |g| g.angle),
                    Tool::Field(4) => {
                        if l.text.is_some() {
                            l.size
                        } else {
                            l.radius
                        }
                    }
                    Tool::Field(5) => l.opacity * 100.,
                    Tool::Field(0) => bounds.x,
                    Tool::Field(1) => bounds.y,
                    _ => 0.,
                };
                self.drag = Some(Drag {
                    tool,
                    origin: self.pointer,
                    initial: bounds,
                    value,
                });
                if matches!(tool, Tool::Seek) {
                    self.drag_to();
                }
                return;
            }
            _ => return,
        }
        self.rebuild();
    }
    fn drag_to(&mut self) {
        let Some(d) = self.drag else { return };
        let dx = self.pointer.0 - d.origin.0;
        let dy = self.pointer.1 - d.origin.1;
        let (x, y) = (dx / self.zoom, dy / self.zoom);
        let r = d.initial;
        if d.tool.inserts() || matches!(d.tool, Tool::Marquee | Tool::Select(_)) {
            return;
        }
        if let Tool::KeyAt(original) = d.tool {
            let t = (original as f32 + dx / self.timeline.w * END as f32)
                .round()
                .clamp(0., END as f32) as u16;
            self.retime(t);
            return;
        }
        let stack = if matches!(d.tool, Tool::Gap) {
            self.selected_group()
                .filter(|id| self.project.stacks.contains_key(id))
        } else {
            None
        };
        if !self.dragged
            && !matches!(d.tool, Tool::Pan | Tool::Seek)
            && (!matches!(d.tool, Tool::Gap) || stack.is_some())
        {
            if dx.abs() < 0.5 && dy.abs() < 0.5 {
                return;
            }
            self.checkpoint();
            self.dragged = true;
        }
        let (x, y) = if matches!(d.tool, Tool::Move) {
            self.snap_delta(x, y)
        } else {
            (x, y)
        };
        let l = &mut self.project.layers[self.selected];
        match d.tool {
            Tool::ShadowField(i) => {
                if let Some((mut dims, ink)) = style::shadow(l) {
                    dims[i] = (d.value + dx)
                        .round()
                        .clamp(if i == 2 { 0. } else { -100. }, 100.);
                    let [x, y, blur] = dims;
                    l.shadow = Some(format!("{x}px {y}px {blur}px {ink}"));
                }
            }
            Tool::Angle => {
                if let Some(mut gradient) = style::Gradient::parse(&l.color) {
                    gradient.angle = (d.value + dx).round().rem_euclid(360.);
                    l.color = gradient.css();
                }
            }
            Tool::Dimension(axis) => {
                self.project.boards[self.board_index][axis] =
                    (d.value + dx).round().clamp(100., 4096.) as u16;
                self.fit();
            }
            Tool::Node(index) => {
                if let Some(mut points) = style::polygon(l)
                    && let Some(p) = points.get_mut(index)
                {
                    let local = |v: f32| (1000. * v).round().clamp(0., 1000.) / 10.;
                    *p = [
                        local(((self.pointer.0 - self.board.x) / self.zoom - r.x) / r.w),
                        local(((self.pointer.1 - self.board.y) / self.zoom - r.y) / r.h),
                    ];
                    l.clip = Some(style::clip(&points));
                }
            }
            Tool::Curve(i) => {
                let curve = if let Some(local) = l.segments.get_mut(&self.time) {
                    local
                } else {
                    l.easing.get_or_insert(LINEAR)
                };
                let control = |v: f32| (v.clamp(0., 1.) * 100.).round() / 100.;
                curve[i] = control((self.pointer.0 - self.curve.x) / self.curve.w);
                curve[i + 1] = control(1. - (self.pointer.1 - self.curve.y) / self.curve.h);
            }
            Tool::Move => {
                if self.originals.is_empty() {
                    l.position(self.time, (r.x + x).round(), (r.y + y).round())
                } else {
                    for &(idx, b) in &self.originals {
                        self.project.layers[idx].position(self.time, b.x + x, b.y + y)
                    }
                }
            }
            Tool::Pan => {
                self.pan = (r.x + dx, r.y + dy);
                return;
            }
            Tool::Gap => {
                self.gap = (d.value + dx).round().clamp(0., 200.);
                if let Some(id) = stack {
                    self.project.stacks.get_mut(&id).unwrap().gap = self.gap as u16;
                } else {
                    return;
                }
            }
            Tool::Resize => {
                (l.w, l.h) = authoring::resize(r, x, y, self.mods.shift_key());
            }
            Tool::Field(0) => l.position(self.time, (d.value + dx).round(), r.y),
            Tool::Field(1) => l.position(self.time, r.x, (d.value + dx).round()),
            Tool::Field(2) => l.w = (r.w + dx).round().max(8.),
            Tool::Field(3) => l.h = (r.h + dx).round().max(8.),
            Tool::Field(4) => {
                if l.text.is_some() {
                    l.size = (d.value + dx).round().clamp(4., 240.)
                } else {
                    l.radius = (d.value + dx).round().clamp(0., 500.)
                }
            }
            Tool::Field(5) => l.opacity = ((d.value + dx) / 100.).clamp(0., 1.),
            Tool::Seek => {
                self.time = (((self.pointer.0 - self.timeline.x) / self.timeline.w).clamp(0., 1.)
                    * END as f32)
                    .round() as u16;
                return;
            }
            _ => return,
        }
        self.rebuild()
    }
}
struct App {
    plugins: plugins::Registry,
    studio: Studio,
    overlay: canto_canvas::inspector::Inspector,
    canvas: Canvas,
}
impl App {
    fn new(gpu: &Gpu) -> Self {
        Self {
            studio: Studio::new(),
            plugins: Default::default(),
            overlay: Default::default(),
            canvas: Canvas::new(gpu),
        }
    }
}
impl Scene for App {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        if let Some(start) = self.studio.playing {
            self.studio.time = ((start.elapsed().as_secs_f64() * self.studio.rate as f64 * 100.)
                % END as f64) as u16;
        }
        let start = Instant::now();
        self.canvas.frame(gpu, target, scale, |c, r| {
            let s = &mut self.studio;
            s.paint(c, r);
            let view = s.draft.as_ref().map_or(&s.view, |d| &d.preview);
            self.overlay.draw_board(
                c,
                r,
                view,
                s.pointer,
                start.elapsed(),
                canto_canvas::inspector::BoardSpace {
                    origin: (s.board.x, s.board.y),
                    scale: s.zoom,
                    clip: s.viewport,
                },
            );
            if self.overlay.profiling() {
                profile::draw_timeline(c, r, self.overlay.frames());
            }
        });
        if self.overlay.profiling() {
            let wait = Instant::now();
            if gpu.device.poll(wgpu::PollType::wait_indefinitely()).is_ok() {
                let now = Instant::now();
                self.overlay.finish_wait(now - start, now - wait);
            }
        }
    }
    fn animating(&self) -> bool {
        self.studio.playing.is_some()
            || (self.overlay.profiling() && self.overlay.frames().len() < 60)
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        if let WindowEvent::KeyboardInput { event, .. } = &e
            && event.state.is_pressed()
            && !event.repeat
            && matches!(
                event.logical_key,
                Key::Named(NamedKey::F1 | NamedKey::F2 | NamedKey::F3 | NamedKey::F9)
            )
        {
            match event.logical_key {
                Key::Named(NamedKey::F9) => {
                    self.studio.message = profile::summarize(self.overlay.frames()).status()
                }
                Key::Named(NamedKey::F1) => self.overlay.toggle(),
                Key::Named(NamedKey::F2) => self.overlay.toggle_performance(),
                _ => {
                    if let Some(path) = FileDialog::new()
                        .set_file_name("studio-trace.json")
                        .save_file()
                    {
                        if let Err(error) = write_trace(&path, &self.overlay) {
                            self.studio.message = error
                        } else {
                            self.studio.message = "Saved frame trace".into()
                        }
                    }
                }
            }
            w.request_redraw();
            return;
        }
        self.overlay.event(match &e {
            WindowEvent::KeyboardInput { .. } => "keyboard",
            WindowEvent::CursorMoved { .. } => "pointer",
            WindowEvent::MouseInput { .. } => "button",
            WindowEvent::MouseWheel { .. } => "scroll",
            _ => "window",
        });
        let s = &mut self.studio;
        if s.draft.is_some() {
            s.draft_event(&self.canvas, w, &e);
            w.request_redraw();
            return;
        }
        if s.inspector == 3
            && !s.preview
            && s.selection.len() == 1
            && s.binding_name.event(&self.canvas, w, &e)
        {
            if s.binding_name.focused() {
                s.binding_name.synchronize_ime(w);
            }
            w.request_redraw();
            return;
        }
        if s.inspector == 0
            && s.project.layers[s.selected].text.is_some()
            && !s.preview
            && s.selection.len() == 1
        {
            let version = s.editor.document.revision();
            if s.editor.event(&self.canvas, w, &e) {
                if version != s.editor.document.revision() {
                    s.checkpoint();
                    s.project.layers[s.selected].text = Some(s.editor.document.text().into());
                    s.rebuild()
                }
                w.request_redraw();
                return;
            }
        }
        match e {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                s.pointer = (p.x, p.y);
                s.drag_to();
                let hot = s.targets.iter().rev().find(|(r, tool)| {
                    inside(*r, s.pointer)
                        && (!matches!(tool, Tool::Move | Tool::Resize)
                            || inside(s.viewport, s.pointer))
                });
                w.set_cursor(match hot.map(|x| x.1) {
                    Some(
                        Tool::Field(_)
                        | Tool::Gap
                        | Tool::Angle
                        | Tool::ShadowField(_)
                        | Tool::Dimension(_)
                        | Tool::KeyAt(_),
                    ) => winit::window::CursorIcon::EwResize,
                    Some(Tool::Move) => winit::window::CursorIcon::Grab,
                    Some(Tool::Resize) => winit::window::CursorIcon::SeResize,
                    Some(_) => winit::window::CursorIcon::Pointer,
                    _ => winit::window::CursorIcon::Default,
                });
            }
            WindowEvent::MouseInput {
                button: MouseButton::Middle,
                state,
                ..
            } => {
                if state.is_pressed() && inside(s.viewport, s.pointer) {
                    s.click(&mut self.canvas, Tool::Pan)
                } else if s.drag.is_some_and(|d| matches!(d.tool, Tool::Pan)) {
                    s.drag = None
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Released {
                    s.release(&mut self.canvas)
                } else if !s.preview
                    && s.board_index == 0
                    && (s.mods.super_key() || s.mods.control_key())
                    && inside(s.viewport, s.pointer)
                {
                    s.playing = None;
                    s.drag = Some(Drag {
                        tool: Tool::Marquee,
                        origin: s.pointer,
                        initial: Rect::default(),
                        value: 0.,
                    });
                } else if s.mods.alt_key() && inside(s.viewport, s.pointer) {
                    s.click(&mut self.canvas, Tool::Pan)
                } else if let Some(&(_, tool)) = s.targets.iter().rev().find(|(r, t)| {
                    inside(*r, s.pointer)
                        && (!matches!(t, Tool::Move | Tool::Resize)
                            || inside(s.viewport, s.pointer))
                }) {
                    if matches!(tool, Tool::Select(_)) && !s.mods.shift_key() && !s.library {
                        s.click(&mut self.canvas, tool);
                        s.drag = Some(Drag {
                            tool,
                            origin: s.pointer,
                            initial: Rect::default(),
                            value: 0.,
                        });
                    } else if tool.inserts() {
                        s.drag = Some(Drag {
                            tool,
                            origin: s.pointer,
                            initial: Rect::default(),
                            value: 0.,
                        });
                    } else {
                        s.click(&mut self.canvas, tool)
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if inside(s.viewport, s.pointer) => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => {
                        p.to_logical::<f32>(w.scale_factor()).y / 90.
                    }
                };
                s.zoom_at(s.pointer, 1.15f32.powf(steps.clamp(-6., 6.)))
            }
            WindowEvent::MouseWheel { delta, .. } if s.pointer.0 < 210. => {
                let up = match delta {
                    MouseScrollDelta::LineDelta(_, v) => v > 0.,
                    MouseScrollDelta::PixelDelta(p) => p.y > 0.,
                };
                if up {
                    s.scroll = s.scroll.saturating_sub(1)
                } else {
                    s.scroll = (s.scroll + 1).min(s.list_len().saturating_sub(1))
                }
            }
            WindowEvent::ModifiersChanged(m) => s.mods = m.state(),
            WindowEvent::Focused(false) => s.drag = None,
            WindowEvent::DroppedFile(path) if path.to_string_lossy().ends_with(".patch.json") => {
                if let Err(e) = s.review_patch(&path) {
                    s.message = e
                }
            }
            WindowEvent::DroppedFile(path) => {
                if let Err(e) = s.load(&mut self.canvas, &path) {
                    s.message = e
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                let step = if s.mods.shift_key() { 10. } else { 1. };
                match event.logical_key.as_ref() {
                    Key::Named(NamedKey::F10)
                        if !event.repeat && !s.preview && s.drag.is_none() =>
                    {
                        if let Err(e) = self.plugins.invoke(s, s.mods.shift_key()) {
                            s.message = e;
                        }
                    }
                    Key::Named(NamedKey::F8) if !event.repeat => s.review_boards(),
                    Key::Named(NamedKey::F7) if !s.preview && !event.repeat => {
                        let id = s.view.elements()[s.selected + 1].id.clone();
                        s.begin_source();
                        if let Some(d) = &mut s.draft {
                            d.reveal(&id);
                        }
                    }
                    Key::Character("t" | "T") if !s.preview && !event.repeat => s.theme_selection(),
                    Key::Character("d" | "D")
                        if !s.preview
                            && !event.repeat
                            && !s.mods.control_key()
                            && !s.mods.super_key() =>
                    {
                        s.distribute(s.mods.shift_key())
                    }
                    Key::Character("a" | "A")
                        if !s.preview
                            && !event.repeat
                            && !s.mods.control_key()
                            && !s.mods.super_key() =>
                    {
                        s.auto_stack(s.mods.shift_key())
                    }
                    Key::Character(k @ ("1" | "2" | "3")) if !s.preview && !event.repeat => {
                        s.insert_component(k)
                    }
                    Key::Named(NamedKey::F4) if !s.preview && !event.repeat => s.copy_style(),
                    Key::Named(NamedKey::F5) if !s.preview && !event.repeat => s.paste_style(),
                    Key::Character("l" | "L") if !s.preview && !event.repeat => {
                        if s.mods.shift_key() {
                            s.unlink()
                        } else {
                            s.copy_selection(true)
                        }
                    }
                    Key::Character("g" | "G") if !s.preview => s.click(
                        &mut self.canvas,
                        if s.mods.shift_key() {
                            Tool::Ungroup
                        } else {
                            Tool::Group
                        },
                    ),
                    Key::Character("e" | "E") if !s.preview => s.begin_source(),
                    Key::Character("0") => s.fit(),
                    Key::Character("[") => s.step_key(false),
                    Key::Character("]") => s.step_key(true),
                    Key::Character("s" | "S")
                        if !s.preview
                            && !event.repeat
                            && !s.mods.control_key()
                            && !s.mods.super_key()
                            && s.time < END
                            && s.project.layers[s.selected].keys.contains_key(&s.time) =>
                    {
                        s.click(&mut self.canvas, Tool::Segment)
                    }
                    Key::Character("k" | "K") if !s.preview => {
                        s.click(&mut self.canvas, Tool::Keyframe)
                    }
                    Key::Named(NamedKey::Home) => {
                        s.playing = None;
                        s.time = 0
                    }
                    Key::Named(NamedKey::End) => {
                        s.playing = None;
                        s.time = END
                    }
                    Key::Character("+" | "=") => s.zoom_at(s.viewport.center(), 1.2),
                    Key::Character("-") => s.zoom_at(s.viewport.center(), 1. / 1.2),
                    Key::Named(NamedKey::ArrowLeft) if !s.preview => s.nudge(-step, 0.),
                    Key::Named(NamedKey::ArrowRight) if !s.preview => s.nudge(step, 0.),
                    Key::Named(NamedKey::ArrowUp) if !s.preview && s.mods.alt_key() => {
                        s.hierarchy_step(true)
                    }
                    Key::Named(NamedKey::ArrowDown) if !s.preview && s.mods.alt_key() => {
                        s.hierarchy_step(false)
                    }
                    Key::Named(NamedKey::ArrowUp) if !s.preview => s.nudge(0., -step),
                    Key::Named(NamedKey::ArrowDown) if !s.preview => s.nudge(0., step),
                    Key::Named(NamedKey::Space) => s.start(),
                    Key::Named(NamedKey::Escape)
                        if s.drag.is_some_and(|d| {
                            d.tool.inserts() || matches!(d.tool, Tool::Marquee | Tool::Select(_))
                        }) =>
                    {
                        s.drag = None
                    }
                    Key::Named(NamedKey::Escape) => {
                        s.preview = false;
                        s.fit();
                        s.select(s.selected)
                    }
                    Key::Named(NamedKey::Delete | NamedKey::Backspace) => {
                        s.click(&mut self.canvas, Tool::Delete)
                    }
                    Key::Character("z" | "Z") if s.mods.super_key() || s.mods.control_key() => {
                        s.restore(!s.mods.shift_key())
                    }
                    Key::Character("p" | "P") => {
                        s.preview = !s.preview;
                        s.fit()
                    }
                    _ => return,
                }
            }
            _ => return,
        }
        if s.editor.focused() {
            s.editor.synchronize_ime(w);
        }
        w.request_redraw();
    }
}
fn write_trace(path: &Path, overlay: &canto_canvas::inspector::Inspector) -> Result<(), String> {
    let file = fs::File::create_new(path).map_err(|e| e.to_string())?;
    let mut trace = overlay.trace();
    trace["fenced_budget"] = serde_json::json!(profile::summarize(overlay.frames()));
    serde_json::to_writer_pretty(file, &trace).map_err(|e| e.to_string())
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let mut patch = None;
    let mut describe = false;
    let mut profile = false;
    let mut trace = None;
    let mut inspect = false;
    let mut graph = false;
    let mut capture = None;
    let mut open = Vec::new();
    let mut source = false;
    let mut export = None;
    let mut poster = None;
    let mut plugins = Vec::new();
    while let Some(option) = args.next() {
        match option.to_str() {
            Some("--plugin") => plugins.push(args.next().expect("plugin JSON path")),
            Some("--patch") => patch = Some(args.next().expect("patch JSON path")),
            Some("--describe") => describe = true,
            Some("--profile") => profile = true,
            Some("--trace") => trace = Some(args.next().expect("new JSON path")),
            Some("--inspect") => inspect = true,
            Some("--graph") => graph = true,
            Some("--source") => source = true,
            Some("--snapshot") => capture = Some(args.next().expect("PNG path")),
            Some("--open") => open.push(args.next().expect(".ui, .css, .rjx or .canto path")),
            Some("--export-rjx") => poster = Some(args.next().expect("new RJX file")),
            Some("--export") => export = Some(args.next().expect("new directory")),
            _ => {
                eprintln!(
                    "Usage: canto-studio [--graph] [--plugin COMMAND.json] [--open FILE] [--describe | --patch FILE] [--source] [--inspect | --profile] [--snapshot FILE | --trace NEW_JSON | --export NEW_FOLDER | --export-rjx NEW_FILE]"
                );
                std::process::exit(2)
            }
        }
    }
    if !plugins.is_empty()
        && (graph
            || describe
            || export.is_some()
            || capture.is_some()
            || trace.is_some()
            || poster.is_some())
    {
        eprintln!("Plugins require the interactive design window");
        std::process::exit(2)
    }
    if poster.is_some()
        && (describe
            || graph
            || source
            || profile
            || inspect
            || trace.is_some()
            || capture.is_some()
            || export.is_some()
            || open.len() > 1)
    {
        eprintln!("RJX export accepts one design and an optional patch");
        std::process::exit(2)
    }
    if (describe || patch.is_some())
        && (graph
            || open.len() > 1
            || describe && (capture.is_some() || export.is_some() || trace.is_some()))
    {
        eprintln!("Patch and describe require one design input. Describe writes only JSON.");
        std::process::exit(2)
    }
    if graph {
        if export.is_some() || open.len() > 1 || source || profile || inspect || trace.is_some() {
            eprintln!("Graph mode accepts --open FILE.json and --snapshot FILE.png");
            std::process::exit(2)
        }
        if let Some(path) = capture {
            snapshot(path, 1100, 824, 1., |g| {
                material::Material::new(g, true, open.first().map(Path::new))
            })
            .unwrap()
        } else {
            window::run_windows(
                vec![
                    window::attributes("Canto Studio · Material graph")
                        .with_inner_size(winit::dpi::LogicalSize::new(1100, 824))
                        .with_min_inner_size(winit::dpi::LogicalSize::new(800, 740)),
                ],
                |g, _| material::Material::new(g, false, open.first().map(Path::new)),
            )
            .unwrap()
        }
        return;
    }
    if trace.is_some() && (open.len() > 1 || capture.is_some() || export.is_some()) {
        eprintln!("Trace requires a single input without --snapshot or --export");
        std::process::exit(2)
    }
    if open.len() > 8 || (open.len() > 1 && (export.is_some() || capture.is_some())) {
        eprintln!("Use up to eight inputs or one for export or snapshot");
        std::process::exit(2);
    }
    let apply = |project: Project| -> Result<Project, String> {
        if let Some(file) = &patch {
            project.patched(Path::new(file))
        } else {
            Ok(project)
        }
    };
    if let Some(path) = poster {
        let result = open
            .first()
            .map_or_else(|| Ok(Project::default()), |f| Project::read(Path::new(f)))
            .and_then(apply)
            .and_then(|p| p.write_poster(Path::new(&path)));
        if let Err(e) = result {
            eprintln!("RJX export failed: {e}");
            std::process::exit(1)
        }
        return;
    }
    if describe {
        let result = open
            .first()
            .map_or_else(
                || Ok(Project::default()),
                |file| Project::read(Path::new(file)),
            )
            .and_then(|project| project.describe(patch.as_deref().map(Path::new)));
        match result {
            Ok(text) => println!("{text}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
        return;
    }
    if let Some(path) = export {
        let result = if let Some(input) = open.first() {
            let input = Path::new(&input);
            Project::read(input).and_then(apply).and_then(|p| {
                let images = p.read_assets(input)?;
                p.export(Path::new(&path), &images)
            })
        } else {
            apply(Project::default()).and_then(|p| p.export(Path::new(&path), &[]))
        };
        if let Err(e) = result {
            eprintln!("Export failed: {e}");
            std::process::exit(1)
        }
        return;
    }
    let create = |gpu: &Gpu, index: usize| {
        let mut app = App::new(gpu);
        for path in &plugins {
            if let Err(e) = app.plugins.load(Path::new(path)) {
                eprintln!("Plugin error: {e}");
                std::process::exit(1);
            }
            app.studio.message =
                "F10 previews the current command · Shift+F10 switches commands".into();
        }
        if let Some(path) = open.get(index)
            && let Err(e) = app.studio.load(&mut app.canvas, Path::new(path))
        {
            eprintln!("Open failed: {e}");
            std::process::exit(1)
        }
        if let Some(file) = &patch {
            match app.studio.project.patched(Path::new(file)) {
                Ok(project) => {
                    app.studio.checkpoint();
                    app.studio.project = project;
                    app.studio.rebuild();
                }
                Err(e) => {
                    eprintln!("Invalid patch: {e}");
                    std::process::exit(1)
                }
            }
        }
        if profile || trace.is_some() {
            app.overlay.toggle_performance()
        } else if inspect {
            app.overlay.toggle();
            app.studio.pointer = (640., 370.);
        }
        if source {
            app.studio.begin_source()
        }
        app
    };
    if let Some(path) = trace.as_ref() {
        let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
        let mut app = create(&g, 0);
        let target =
            canto_canvas::shader::viewport(&g, &mut app.canvas, "studio-trace", 1280, 824).unwrap();
        for i in 0..70 {
            app.studio.time = (i * 4) % END;
            app.render(&g, &target, 1.);
        }
        if let Err(error) = write_trace(Path::new(path), &app.overlay) {
            eprintln!("{error}");
            std::process::exit(1)
        }
    } else if let Some(path) = capture {
        snapshot(path, 1280, 824, 1., |g| create(g, 0)).unwrap();
    } else {
        window::run_windows(
            (0..open.len().max(1))
                .map(|i| {
                    let title = open
                        .get(i)
                        .and_then(|f| Path::new(f).file_name())
                        .map_or_else(
                            || "Canto Studio".to_owned(),
                            |f| format!("Canto Studio · {}", f.to_string_lossy()),
                        );
                    window::attributes(&title)
                        .with_inner_size(winit::dpi::LogicalSize::new(1280, 824))
                        .with_min_inner_size(winit::dpi::LogicalSize::new(1030, 740))
                })
                .collect(),
            create,
        )
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hud_layout_opens_and_preserves_the_animated_ship() {
        let mut p = Project::from_sources(
            include_str!("../scenes/Vector.ui"),
            include_str!("../scenes/Vector.css"),
        )
        .unwrap();
        let ship = p
            .layers
            .iter_mut()
            .find(|l| l.id.as_deref() == Some("hull"))
            .unwrap();
        assert_eq!(ship.bounds(150).y, 190.);
        ship.position(150, 265., 180.);
        let (xml, css) = p.source();
        let reopened = Project::from_sources(&xml, &css).unwrap();
        assert_eq!(reopened.layers.len(), 28);
        let ship = reopened
            .layers
            .iter()
            .find(|l| l.id.as_deref() == Some("hull"))
            .unwrap();
        assert_eq!(ship.bounds(150).y, 180.);
        assert_eq!(ship.bounds(150).x, 265.);
        canto_canvas::compiler::compile(&xml, &css).unwrap();
    }
    #[test]
    fn drag_keyframe_undo_and_export() {
        let mut editor = Studio::new();
        editor.checkpoint();
        let before = editor.project.layers[0].bounds(150);
        editor.time = 150;
        editor.drag = Some(Drag {
            tool: Tool::Move,
            origin: (0., 0.),
            initial: before,
            value: 0.,
        });
        editor.pointer = (25., 8.);
        editor.drag_to();
        assert_eq!(editor.project.layers[0].bounds(150).x, before.x + 25.);
        editor.restore(true);
        assert_eq!(editor.project.layers[0].bounds(150).x, before.x);
        editor.restore(false);
        let dir = std::env::temp_dir().join(format!(
            "canto-postcard-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        editor.project.export(&dir, &[]).unwrap();
        assert!(editor.project.export(&dir, &[]).is_err());
        for name in ["view", "Postcard"] {
            let stylesheet = if name == "view" { "style" } else { name };
            canto_canvas::compiler::compile_file(
                &dir.join(format!("{name}.ui")),
                &dir.join(format!("{stylesheet}.css")),
            )
            .unwrap();
        }
        let restored: Project =
            serde_json::from_slice(&fs::read(dir.join("scene.canto")).unwrap()).unwrap();
        assert_eq!(restored.layers[0].bounds(150).x, before.x + 25.);
        fs::remove_dir_all(dir).unwrap()
    }
}
