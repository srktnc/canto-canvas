use crate::{
    motion::{Motion, Visual},
    paint::{Canvas, Color, Paint, Rect},
    style::{Sheet, Style},
};
use femtovg::{LayerEffects, Transform2D};
use std::time::{Duration, Instant};
use taffy::prelude::{AvailableSpace, NodeId, Size, TaffyTree, length};

#[derive(PartialEq, Debug)]
pub enum Action {
    Click(String),
    Slide(String, f32),
}
#[derive(PartialEq, Debug)]
pub enum Pointer {
    Move,
    Down,
    Up,
}
pub struct Element {
    pub tag: String,
    pub id: String,
    pub text: String,
    pub bounds: Rect,
    pub checked: bool,
    pub value: f32,
    parent: Option<usize>,
    end: usize,
    world: Transform2D,
    node: NodeId,
    style: Style,
    rules: Vec<usize>,
    src: String,
    layout_motion: crate::motion::LayoutMotion,
    disabled: bool,
    visual: Visual,
    motion: Option<Motion>,
}
impl Element {
    fn local(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let [a, b, c, d, _, _] = self.world.0;
        ((a * d - b * c).abs() >= 1e-6).then(|| self.world.inverse().transform_point(x, y))
    }
}
pub struct Ui {
    tree: TaffyTree<()>,
    sheet: Sheet,
    dark: bool,
    focus: Option<usize>,
    elements: Vec<Element>,
    size: Option<(f32, f32)>,
    hover: Option<usize>,
    pressed: Option<usize>,
    running: bool,
    epoch: Option<Instant>,
    animation_start: Option<f64>,
}
impl Ui {
    pub fn parse(xml: &str, css: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
        let mut ui = Self {
            tree: TaffyTree::new(),
            sheet: Sheet::parse(css)?,
            dark: true,
            focus: None,
            elements: vec![],
            size: None,
            hover: None,
            pressed: None,
            running: false,
            epoch: None,
            animation_start: Some(0.),
        };
        ui.build(doc.root_element(), None)?;
        Ok(ui)
    }
    fn build(
        &mut self,
        el: roxmltree::Node<'_, '_>,
        parent: Option<usize>,
    ) -> Result<NodeId, String> {
        let tag = el.tag_name().name();
        let id = el.attribute("id").unwrap_or("");
        if matches!(tag, "Button" | "Slider") && id.is_empty() {
            return Err(format!("{tag} needs an id"));
        }
        if !id.is_empty() && self.elements.iter().any(|e| e.id == id) {
            return Err(format!("duplicate id {id}"));
        }
        let rules = self.sheet.matching(el);
        let style = self.sheet.resolve(
            &rules,
            parent.map(|i| &self.elements[i].style),
            crate::values::Context {
                root: self.elements.first().map_or(14., |r| r.style.size),
                ..Default::default()
            },
        )?;
        let node = self.tree.new_leaf(style.layout.clone()).unwrap();
        let index = self.elements.len();
        self.elements.push(Element {
            tag: tag.into(),
            id: id.into(),
            text: el.text().unwrap_or("").trim().into(),
            bounds: Rect::default(),
            checked: false,
            value: 0.,
            parent,
            end: index + 1,
            world: Transform2D::identity(),
            node,
            visual: style.base,
            motion: None,
            style,
            rules,
            src: el.attribute("src").unwrap_or_default().to_owned(),
            layout_motion: Default::default(),
            disabled: el.has_attribute("disabled"),
        });
        for child in el.children().filter(|c| c.is_element()) {
            let child = self.build(child, Some(index))?;
            self.tree.add_child(node, child).unwrap();
        }
        self.elements[index].end = self.elements.len();
        Ok(node)
    }
    pub fn layout(&mut self, w: f32, h: f32) {
        if self.size == Some((w, h)) {
            return;
        }
        let root = &self.elements[0];
        let mut style = root.style.layout.clone();
        style.size = Size {
            width: length(w),
            height: length(h),
        };
        self.tree.set_style(root.node, style).unwrap();
        self.tree
            .compute_layout(
                root.node,
                Size {
                    width: AvailableSpace::Definite(w),
                    height: AvailableSpace::Definite(h),
                },
            )
            .unwrap();
        // Preorder ensures the parent's absolute origin is already known.
        for i in 0..self.elements.len() {
            let el = &self.elements[i];
            let p = el
                .parent
                .map(|j| self.elements[j].bounds)
                .unwrap_or_default();
            let l = self.tree.layout(el.node).unwrap();
            self.elements[i].bounds = Rect::new(
                p.x + l.location.x,
                p.y + l.location.y,
                l.size.width,
                l.size.height,
            );
        }
        self.size = Some((w, h));
        self.update_transforms();
    }
    fn update_transforms(&mut self) {
        for i in 0..self.elements.len() {
            let el = &self.elements[i];
            let mut m = el.visual.matrix(el.bounds);
            if let Some(parent) = el.parent {
                m *= self.elements[parent].world;
            }
            self.elements[i].world = m;
        }
    }
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Element> {
        self.elements.iter_mut().find(|el| el.id == id)
    }
    pub fn hovering(&self) -> bool {
        self.hover.is_some()
    }
    pub fn cancel(&mut self) {
        self.pressed = None;
        self.hover = None;
    }
    pub fn pointer(&mut self, x: f32, y: f32, phase: Pointer) -> Option<Action> {
        self.hover = self.elements.iter().rposition(|el| {
            if el.disabled || !matches!(el.tag.as_str(), "Button" | "Slider") {
                return false;
            }
            let Some((x, y)) = el.local(x, y) else {
                return false;
            };
            let r = el.bounds;
            x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
        });
        if phase == Pointer::Down {
            self.pressed = self.hover;
            self.focus = self.hover;
        }
        let index = self.pressed?;
        if phase == Pointer::Up {
            self.pressed = None;
        }
        let el = &mut self.elements[index];
        if el.tag == "Slider" {
            let (x, _) = el.local(x, y)?;
            el.value = ((x - el.bounds.x - 7.) / (el.bounds.w - 14.).max(1.)).clamp(0., 1.);
            return Some(Action::Slide(el.id.clone(), el.value));
        }
        (phase == Pointer::Up && self.hover == Some(index)).then(|| Action::Click(el.id.clone()))
    }
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }
    /// Whether to request another frame after drawing the UI.
    pub fn animating(&self) -> bool {
        self.running
    }
    /// Replay keyframes on the next draw, preserving state transitions.
    pub fn restart_animations(&mut self) {
        self.animation_start = None;
        self.running = true;
    }
    fn update(&mut self, now: f64) {
        let elapsed = (now - *self.animation_start.get_or_insert(now)).max(0.);
        self.running = false;
        for (i, el) in self.elements.iter_mut().enumerate() {
            let s = &el.style;
            let mut target = s.base;
            if self.hover == Some(i) {
                s.hover.apply(&mut target)
            }
            if self.focus == Some(i) {
                s.focus.apply(&mut target)
            }
            if el.checked {
                s.checked.apply(&mut target)
            }
            if self.pressed == Some(i) {
                s.active.apply(&mut target)
            }
            let motion = el.motion.get_or_insert_with(|| Motion::new(target));
            el.visual = motion.update(target, &s.transitions, now, &mut self.running);
            s.animation
                .apply(elapsed, &mut el.visual, &mut self.running);
            s.path.apply(&mut el.visual);
            el.layout_motion.apply(
                el.bounds,
                s.layout_transition,
                now,
                &mut el.visual,
                &mut self.running,
            );
        }
        self.update_transforms();
    }
    pub fn draw(&mut self, c: &mut Canvas, custom: impl FnMut(&mut Canvas, &Element)) {
        let now = Instant::now();
        let elapsed = now - *self.epoch.get_or_insert(now);
        self.draw_at(c, elapsed, custom);
    }
    /// Supply nondecreasing time since the first frame for deterministic rendering.
    pub fn draw_at(
        &mut self,
        c: &mut Canvas,
        elapsed: Duration,
        mut custom: impl FnMut(&mut Canvas, &Element),
    ) {
        self.update(elapsed.as_secs_f64());
        self.draw_node(0, c, &mut custom);
    }
    fn draw_node(
        &self,
        index: usize,
        c: &mut Canvas,
        custom: &mut impl FnMut(&mut Canvas, &Element),
    ) {
        let el = &self.elements[index];
        let s = &el.style;
        let r = el.bounds;
        if el.visual.opacity <= 0. || el.visual.transform.scale == 0. {
            return;
        }
        c.vg.save();
        c.vg.set_transform(&el.visual.matrix(r));
        s.decoration.begin(c, r);
        if el.visual.opacity < 1. {
            let _ =
                c.vg.begin_layer(&LayerEffects::new().with_opacity(el.visual.opacity));
        }
        let hover = Some(index) == self.hover;
        s.decoration.paint(c, r, el.visual.bg);
        if el.tag == "Image" {
            s.decoration.image(c, r, &el.src);
        }
        if !el.text.is_empty() {
            s.decoration.text_shadows(
                c,
                r,
                &el.text,
                &c.font(s.color, s.size, s.weight, s.serif),
                s.align,
            );
            c.text(
                r,
                &el.text,
                c.font(s.color, s.size, s.weight, s.serif),
                s.align,
            );
        }
        if el.tag == "Slider" {
            let (x, y) = (r.x + 7., r.center().1);
            let width = (r.w - 14.).max(0.);
            let fill = width * el.value.clamp(0., 1.);
            c.rect(
                Rect::new(x, y - 2., width, 4.),
                2.,
                &Paint::color(Color::hex("353541")),
            );
            if fill > 0. {
                c.rect(Rect::new(x, y - 2., fill, 4.), 2., &Paint::color(s.color));
            }
            c.dot(x + fill, y, if hover { 7. } else { 5.5 }, Color::white());
        }
        if el.tag == "Canvas" {
            c.vg.save();
            custom(c, el);
            c.vg.restore();
        }
        let mut child = index + 1;
        while child < el.end {
            self.draw_node(child, c, custom);
            child = self.elements[child].end;
        }
        if el.visual.opacity < 1. {
            c.vg.end_layer();
        }
        s.decoration.end(c);
        c.vg.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_boxes_follow_parent_size_and_selector_priority() {
        let mut ui=Ui::parse(r#"<Box><Box class="row"><Text id="a">Hi</Text><Box class="fill"/></Box></Box>"#,
            "#a{width:40px} Text{width:20px} Box{padding:5px} .row{flex-direction:row;gap:8px} .fill{flex-grow:1}").unwrap();
        for w in [200., 300.] {
            ui.layout(w, 100.);
            assert_eq!(ui.elements[3].bounds.x, 58.);
            assert_eq!(ui.elements[3].bounds.w, w - 68.);
        }
    }
    #[test]
    fn drag_stays_captured_and_click_requires_release_inside() {
        let mut ui = Ui::parse(
            "<Box><Slider id='s'/><Button id='b'/></Box>",
            "Slider{height:20px} Button{height:30px}",
        )
        .unwrap();
        ui.layout(100., 100.);
        assert_eq!(
            ui.pointer(50., 10., Pointer::Down),
            Some(Action::Slide("s".into(), 0.5))
        );
        assert_eq!(
            ui.pointer(200., 40., Pointer::Up),
            Some(Action::Slide("s".into(), 1.))
        );
        ui.pointer(10., 35., Pointer::Down);
        assert_eq!(ui.pointer(200., 35., Pointer::Up), None);
        ui.pointer(10., 35., Pointer::Down);
        assert_eq!(
            ui.pointer(10., 35., Pointer::Up),
            Some(Action::Click("b".into()))
        );
    }
    #[test]
    fn transforms_affect_nested_pointer_coordinates_without_reflow() {
        let mut ui=Ui::parse("<Box><Slider id='s'/></Box>",
            "Box{transform:translate(100px,20px)} Slider{height:20px; transform:rotate(90deg) scale(2)}").unwrap();
        ui.layout(100., 100.);
        assert_eq!(ui.elements[1].bounds.x, 0.);
        assert_eq!(ui.pointer(50., 10., Pointer::Down), None);
        let Some(Action::Slide(_, v)) = ui.pointer(150., 73., Pointer::Down) else {
            panic!()
        };
        assert!((v - 0.75).abs() < 0.001);
        let mut hidden = Ui::parse("<Button id='b'/>", "Button{transform:scale(0)}").unwrap();
        hidden.layout(100., 100.);
        hidden.pointer(50., 50., Pointer::Move);
        assert!(!hidden.hovering());
    }
    #[test]
    fn transitions_retarget_from_the_current_frame() {
        let mut ui = Ui::parse(
            "<Button id='b'/>",
            "Button{transition: transform 1s linear, opacity 200ms linear}
             Button:hover{transform:translateY(-10px); opacity:0.4}
             Button:active{transform:scale(0.9)}",
        )
        .unwrap();
        ui.layout(100., 100.);
        ui.update(0.);
        ui.pointer(50., 50., Pointer::Move);
        ui.update(1.);
        ui.update(1.5);
        assert!(ui.animating());
        assert_eq!(ui.elements[0].visual.transform.y, -5.);
        assert_eq!(ui.elements[0].visual.opacity, 0.4);
        ui.cancel();
        ui.update(1.5);
        assert_eq!(ui.elements[0].visual.transform.y, -5.);
        ui.update(2.);
        assert_eq!(ui.elements[0].visual.transform.y, -2.5);
        ui.update(2.5);
        assert!(!ui.animating());
        ui.pointer(50., 50., Pointer::Down);
        ui.update(3.);
        ui.update(4.);
        assert_eq!(ui.elements[0].visual.transform.scale, 0.9);
    }
    #[test]
    fn keyframes_sample_properties_independently_and_hold_the_end() {
        let mut ui = Ui::parse(
            "<Box/>",
            "Box { animation: rise 1s linear forwards; }
            @keyframes rise { from {opacity:0;transform:translateY(40px)}
              50% {opacity:0.8} to {transform:translateY(-10px);opacity:0.9} }",
        )
        .unwrap();
        ui.update(0.5);
        let v = ui.elements[0].visual;
        assert_eq!(v.opacity, 0.8);
        assert_eq!(v.transform.y, 15.);
        assert!(ui.animating());
        ui.update(1.);
        assert_eq!(ui.elements[0].visual.opacity, 0.9);
        assert!(!ui.animating());
        ui.restart_animations();
        ui.update(41.);
        assert_eq!(ui.elements[0].visual.opacity, 0.);
        assert!(ui.animating());
    }
    #[test]
    fn keyframe_iteration_and_validation() {
        let frames = "@keyframes pulse { 0%,100% { opacity: 0; } 25% {opacity:1} }";
        let mut ui = Ui::parse(
            "<Box/>",
            &format!("{frames} Box{{animation:pulse 500ms linear 2 alternate}}"),
        )
        .unwrap();
        ui.update(0.875);
        assert_eq!(ui.elements[0].visual.opacity, 1.);
        ui.update(1.);
        assert_eq!(ui.elements[0].visual.opacity, 1.);
        assert!(!ui.animating());
        let mut ui = Ui::parse(
            "<Box/>",
            &format!("{frames} Box{{animation:pulse 1s linear infinite}}"),
        )
        .unwrap();
        ui.update(501.125);
        assert_eq!(ui.elements[0].visual.opacity, 0.5);
        assert!(ui.animating());
        for css in [
            "Box{animation:nope 1s}",
            "@keyframes bad{101%{opacity:1}}",
            "@keyframes bad{0%{height:1px}}",
            "Box{transition:opacity -1s}",
            "Box{transform:translateY(1invalid)}",
        ] {
            assert!(Ui::parse("<Box/>", css).is_err(), "{css}");
        }
    }
    #[test]
    fn milliseconds_end_on_the_requested_frame() {
        let mut ui=Ui::parse("<Box/>","Box {animation: fade 200ms linear 3} @keyframes fade { from {opacity:0} to {opacity:0.5} }").unwrap();
        ui.update(0.2);
        assert_eq!(ui.elements[0].visual.opacity, 0.);
        ui.update(0.6);
        assert!(!ui.animating());
        assert_eq!(ui.elements[0].visual.opacity, 1.);
    }
    #[test]
    fn cascade_variables_math_and_structural_selectors() {
        let mut ui = Ui::parse(
            "<Box><Text/><Text id='second' class='card' role='note'/></Box>",
            "
        :root { --base: 5px; font-size: 20px; color: hsl(120 100% 50%); }
        #second { width: 10px; }
        Box > Text.card[role='note']:nth-child(2) { width: calc(2em + var(--base) * 2) !important; }
        .other,Text + Text { height: clamp(5px, var(--missing, 1rem), 50px); }
        ",
        )
        .unwrap();
        ui.layout(300., 200.);
        let el = &ui.elements[2];
        assert_eq!((el.bounds.w, el.bounds.h), (50., 20.));
        assert_eq!(el.style.color, Color::rgb(0, 255, 0));
        for c in [
            "oklch(70% 0.18 280)",
            "rgba(255, 0, 0, 0.4)",
            "hsla(25, 50%, 50%, 0.5)",
            "#fda",
        ] {
            assert!(crate::style::color(c).is_ok(), "{c}");
        }
        assert!(Ui::parse("<Box/>", "Box{--a:var(--b);--b:var(--a);width:var(--a)}").is_err());
    }
    #[test]
    fn reject_invalid_documents() {
        assert!(Ui::parse("<Box>", "").is_err());
        assert!(Ui::parse("<Box/>", "Box { backgrond: #123456; }").is_err());
        assert!(Ui::parse("<Box id='a'><Text id='a'/></Box>", "").is_err());
    }
}
