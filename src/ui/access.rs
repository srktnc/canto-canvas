use super::{Action, Ui, events::Events};
use accesskit::{
    Action as Request, ActionData, ActionRequest, Live, Node, NodeId, Rect, Role, TreeId, TreeInfo,
    TreeUpdate,
};

impl Ui {
    fn access_hidden(&self, i: usize) -> bool {
        let el = &self.elements[i];
        el.style.hidden
            || el.style.layout.display == taffy::Display::None
            || self.attribute(i, "aria-hidden") == Some("true")
    }

    /// Emit a complete tree on demand. Bounds are in client device pixels.
    pub fn accessibility_tree(&self, scale: f64) -> TreeUpdate {
        let id = |i: usize| NodeId(i as u64 + 1);
        let mut nodes = Vec::new();
        let mut focus = id(0);
        let mut skip = 0;
        for (i, el) in self.elements.iter().enumerate() {
            if i < skip {
                continue;
            }
            if i > 0 && self.access_hidden(i) {
                skip = el.subtree_end;
                continue;
            }
            let role = if i == 0 {
                Role::Window
            } else {
                match (el.tag.as_str(), self.attribute(i, "role")) {
                    ("Button", Some("checkbox")) => Role::CheckBox,
                    ("Button", Some("switch")) => Role::Switch,
                    ("Button", Some("radio")) => Role::RadioButton,
                    ("Button", Some("link")) => Role::Link,
                    ("Button", Some("tab")) => Role::Tab,
                    ("Button", _) => Role::Button,
                    ("Slider", _) => Role::Slider,
                    (_, Some("group")) => Role::Group,
                    (_, Some("list")) => Role::List,
                    (_, Some("listitem")) => Role::ListItem,
                    (_, Some("dialog")) => Role::Dialog,
                    (_, Some("heading")) => Role::Heading,
                    (_, Some("status")) => Role::Status,
                    (_, Some("alert")) => Role::Alert,
                    (_, Some("navigation")) => Role::Navigation,
                    (_, Some("tablist")) => Role::TabList,
                    (_, Some("tabpanel")) => Role::TabPanel,
                    ("Text", _) => Role::Label,
                    ("Image" | "Viewport3D", _) => Role::Image,
                    _ => Role::GenericContainer,
                }
            };
            let mut node = Node::new(role);
            let r = el.bounds;
            let m = self.world(i);
            let mut bounds = Rect {
                x0: f64::INFINITY,
                y0: f64::INFINITY,
                x1: f64::NEG_INFINITY,
                y1: f64::NEG_INFINITY,
            };
            for (x, y) in [
                (r.x, r.y),
                (r.x + r.w, r.y),
                (r.x, r.y + r.h),
                (r.x + r.w, r.y + r.h),
            ] {
                let (x, y) = m.transform_point(x, y);
                let (x, y) = (x as f64 * scale, y as f64 * scale);
                bounds.x0 = bounds.x0.min(x);
                bounds.y0 = bounds.y0.min(y);
                bounds.x1 = bounds.x1.max(x);
                bounds.y1 = bounds.y1.max(y);
            }
            node.set_bounds(bounds);
            let refs = |attr: &str| {
                self.attribute(i, attr)
                    .unwrap_or("")
                    .split_whitespace()
                    .filter_map(|name| {
                        let index = *self.index.get(name)?;
                        (index != i
                            && !std::iter::successors(Some(index), |&j| self.elements[j].parent)
                                .any(|j| self.access_hidden(j)))
                        .then_some(id(index))
                    })
                    .collect::<Vec<_>>()
            };
            let labels = refs("aria-labelledby");
            if !labels.is_empty() {
                node.set_labelled_by(labels);
            } else if let Some(label) = self
                .attribute(i, "aria-label")
                .or_else(|| self.attribute(i, "alt"))
            {
                node.set_label(label);
            } else if !el.text.is_empty() {
                node.set_label(el.text.clone())
            } else if !el.id.is_empty() {
                node.set_label(el.id.clone())
            }
            let descriptions = refs("aria-describedby");
            if !descriptions.is_empty() {
                node.set_described_by(descriptions)
            } else if let Some(description) = self.attribute(i, "aria-description") {
                node.set_description(description);
            }
            if let Some(expanded) = self
                .attribute(i, "aria-expanded")
                .and_then(|s| s.parse::<bool>().ok())
            {
                node.set_expanded(expanded)
            }
            match self.attribute(i, "aria-live") {
                Some("polite") => node.set_live(Live::Polite),
                Some("assertive") => node.set_live(Live::Assertive),
                None if role == Role::Status => node.set_live(Live::Polite),
                None if role == Role::Alert => node.set_live(Live::Assertive),
                _ => (),
            }
            if matches!(role, Role::CheckBox | Role::RadioButton | Role::Switch) {
                node.set_toggled(el.checked.into());
            }
            if role == Role::Tab {
                node.set_selected(el.checked);
            }
            let enabled = self.interactive(i);
            if enabled && self.focus == Some(i) {
                focus = id(i);
            }
            if !enabled {
                node.set_disabled();
            }
            if role == Role::Slider {
                node.set_numeric_value(el.value as f64);
                node.set_min_numeric_value(0.);
                node.set_max_numeric_value(1.);
                node.set_numeric_value_step(0.05);
                if enabled {
                    for op in [
                        Request::Focus,
                        Request::Increment,
                        Request::Decrement,
                        Request::SetValue,
                    ] {
                        node.add_action(op)
                    }
                }
            }
            if el.tag == "Button" && enabled {
                node.add_action(Request::Click);
                node.add_action(Request::Focus);
            }
            node.set_children(
                el.children
                    .iter()
                    .copied()
                    .filter(|&j| !self.access_hidden(j))
                    .map(id)
                    .collect::<Vec<_>>(),
            );
            nodes.push((id(i), node));
        }
        TreeUpdate {
            tree: Some(TreeInfo::new(id(0))),
            nodes,
            tree_id: TreeId::ROOT,
            focus,
        }
    }
    pub fn accessibility_action(&mut self, request: ActionRequest) -> Option<Action> {
        if request.target_tree != TreeId::ROOT {
            return None;
        }
        let index = usize::try_from(request.target_node.0.checked_sub(1)?).ok()?;
        if index >= self.elements.len()
            || !self.interactive(index)
            || std::iter::successors(Some(index), |&i| self.elements[i].parent)
                .any(|i| self.access_hidden(i))
        {
            return None;
        }
        let el = &mut self.elements[index];
        match (el.tag.as_str(), request.action) {
            ("Button" | "Slider", Request::Focus) => {
                self.focus_visible = true;
                self.focus = Some(index);
                self.revision = super::revision();
                None
            }
            ("Button", Request::Click) => Some(Action::Click(el.id.clone())),
            ("Slider", op) => {
                let value = match (op, request.data) {
                    (Request::SetValue, Some(ActionData::NumericValue(v))) if v.is_finite() => {
                        v as f32
                    }
                    (Request::Increment, _) => el.value + 0.05,
                    (Request::Decrement, _) => el.value - 0.05,
                    _ => return None,
                };
                self.revision = super::revision();
                el.value = value.clamp(0., 1.);
                Some(Action::Slide(el.id.clone(), el.value))
            }
            _ => None,
        }
    }
}

#[test]
fn accessible_actions_respect_disabled_controls() {
    let mut ui=Ui::parse("<Window><Button id='a'>Save</Button><Button id='b' disabled='true'/><Slider id='s'/></Window>","Button{height:32px}").unwrap();
    ui.layout(200., 120.);
    let tree = ui.accessibility_tree(2.);
    assert_eq!(tree.nodes[1].1.bounds().unwrap().y1, 64.);
    let req = |n, action| ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: NodeId(n),
        data: None,
    };
    assert_eq!(
        ui.accessibility_action(req(2, Request::Click)),
        Some(Action::Click("a".into()))
    );
    assert_eq!(ui.accessibility_action(req(3, Request::Click)), None);
    assert_eq!(
        ui.accessibility_action(req(4, Request::Increment)),
        Some(Action::Slide("s".into(), 0.05))
    );
}

impl Events {
    /// Route assistive actions through the same modal scope and listeners as native input.
    pub fn accessibility_action(&mut self, ui: &mut Ui, request: ActionRequest) -> Option<Action> {
        let i = usize::try_from(request.target_node.0.checked_sub(1)?).ok()?;
        if !self.in_scope(ui, i) {
            return None;
        }
        let old = ui.focus;
        let action = ui.accessibility_action(request);
        self.changed_focus(ui, old);
        if let Some(a) = &action {
            self.notify_action(ui, a);
        }
        action
    }
}

#[test]
fn semantics_and_assistive_actions_share_event_routing() {
    use super::events::{EventKind, EventPhase};
    let mut ui=Ui::parse("<Window><Button id='save' role='switch' aria-label='Auto-save' aria-description='Save after edits'/><Box aria-hidden='true'><Button id='hide'/></Box><Text role='status' id='status'/></Window>","").unwrap();
    ui.set_checked("save", true);
    ui.layout(200., 100.);
    let tree = ui.accessibility_tree(1.);
    assert_eq!(tree.nodes.len(), 3);
    let n = &tree.nodes[1].1;
    assert_eq!(n.role(), Role::Switch);
    assert_eq!(n.label(), Some("Auto-save"));
    assert_eq!(n.description(), Some("Save after edits"));
    assert_eq!(n.toggled(), Some(accesskit::Toggled::True));
    assert_eq!(tree.nodes[2].1.live(), Some(Live::Polite));
    let mut events = Events::default();
    events.on("save", EventPhase::Bubble, |e, ui| {
        if e.kind == EventKind::Click {
            ui.set_text("status", "saved");
        }
    });
    let req = |n, action| ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: NodeId(n),
        data: None,
    };
    assert_eq!(
        events.accessibility_action(&mut ui, req(4, Request::Click)),
        None
    );
    events.accessibility_action(&mut ui, req(2, Request::Focus));
    assert_eq!(ui.accessibility_tree(1.).focus, NodeId(2));
    events.accessibility_action(&mut ui, req(2, Request::Click));
    assert_eq!(ui.get("status").unwrap().text, "saved");
}
