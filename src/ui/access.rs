use super::{Action, Ui};
use accesskit::{
    Action as Request, ActionData, ActionRequest, Node, NodeId, Rect, Role, TreeId, TreeInfo,
    TreeUpdate,
};

impl Ui {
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
            if i > 0 && (el.style.hidden || el.style.layout.display == taffy::Display::None) {
                skip = el.subtree_end;
                continue;
            }
            let role = if i == 0 {
                Role::Window
            } else {
                match el.tag.as_str() {
                    "Button" => Role::Button,
                    "Slider" => Role::Slider,
                    "Text" => Role::Label,
                    "Image" => Role::Image,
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
            if !el.text.is_empty() {
                node.set_label(el.text.clone())
            } else if !el.id.is_empty() {
                node.set_label(el.id.clone())
            }
            if self.focus == Some(i) {
                focus = id(i);
            }
            if el.disabled {
                node.set_disabled();
            }
            if role == Role::Slider {
                node.set_numeric_value(el.value as f64);
                node.set_min_numeric_value(0.);
                node.set_max_numeric_value(1.);
                node.set_numeric_value_step(0.05);
                if !el.disabled {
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
            if role == Role::Button && !el.disabled {
                node.add_action(Request::Click);
                node.add_action(Request::Focus);
            }
            node.set_children(
                el.children
                    .iter()
                    .copied()
                    .filter(|&j| {
                        !self.elements[j].style.hidden
                            && self.elements[j].style.layout.display != taffy::Display::None
                    })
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
        let el = self.elements.get_mut(index)?;
        if el.disabled || (el.style.hidden || el.style.layout.display == taffy::Display::None) {
            return None;
        }
        match (el.tag.as_str(), request.action) {
            ("Button" | "Slider", Request::Focus) => {
                self.focus = Some(index);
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
