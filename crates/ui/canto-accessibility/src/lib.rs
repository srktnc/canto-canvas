//! AccessKit semantics shared by Canto hosts and native controls.
use accesskit::{Action as Request, Live, Node, Rect, Role};
/// Choose the semantic role of a non-root Canto element.
pub fn role(tag: &str, explicit: Option<&str>) -> Role {
    match (tag, explicit) {
        ("Button", Some("checkbox")) => Role::CheckBox,
        ("Button", Some("switch")) => Role::Switch,
        ("Button", Some("radio")) => Role::RadioButton,
        ("Button", Some("link")) => Role::Link,
        ("Button", Some("tab")) => Role::Tab,
        ("Button", Some("menuitem")) => Role::MenuItem,
        ("Button", Some("treeitem")) => Role::TreeItem,
        ("Button", _) => Role::Button,
        ("Slider", _) => Role::Slider,
        (_, Some("tree")) => Role::Tree,
        (_, Some("treeitem")) => Role::TreeItem,
        (_, Some("menu")) => Role::Menu,
        (_, Some("table")) => Role::Table,
        (_, Some("grid")) => Role::Grid,
        (_, Some("treegrid")) => Role::TreeGrid,
        (_, Some("columnheader")) => Role::ColumnHeader,
        (_, Some("rowheader")) => Role::RowHeader,
        (_, Some("row")) => Role::Row,
        (_, Some("cell")) => Role::Cell,
        (_, Some("gridcell")) => Role::GridCell,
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
}
/// Convert a layout rectangle to device bounds after the host transform.
pub fn bounds(r: canto_math::Rect, scale: f64, point: impl Fn(f32, f32) -> (f32, f32)) -> Rect {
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
        let (x, y) = point(x, y);
        let (x, y) = (x as f64 * scale, y as f64 * scale);
        bounds.x0 = bounds.x0.min(x);
        bounds.y0 = bounds.y0.min(y);
        bounds.x1 = bounds.x1.max(x);
        bounds.y1 = bounds.y1.max(y);
    }

    bounds
}
/// Set live region defaults, toggled states, slider values and supported actions.
pub fn configure(
    node: &mut Node,
    live: Option<&str>,
    checked: bool,
    enabled: bool,
    value: f32,
    button: bool,
) {
    let role = node.role();
    match live {
        Some("polite") => node.set_live(Live::Polite),
        Some("assertive") => node.set_live(Live::Assertive),
        None if role == Role::Status => node.set_live(Live::Polite),
        None if role == Role::Alert => node.set_live(Live::Assertive),
        _ => (),
    }
    if matches!(role, Role::CheckBox | Role::RadioButton | Role::Switch) {
        node.set_toggled(checked.into());
    }
    if role == Role::Tab {
        node.set_selected(checked);
    }
    if !enabled {
        node.set_disabled();
    }
    if role == Role::Slider {
        node.set_numeric_value(value as f64);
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
    if button && enabled {
        node.add_action(Request::Click);
        node.add_action(Request::Focus);
    }
}

#[test]
fn role_mapping_and_transformed_bounds() {
    assert_eq!(role("Button", Some("radio")), Role::RadioButton);
    let mut node = Node::new(role("Text", Some("alert")));
    configure(&mut node, None, false, true, 0., false);
    assert_eq!(node.live(), Some(Live::Assertive));
    let b = bounds(canto_math::Rect::new(1., 2., 3., 4.), 2., |x, y| (-y, x));
    assert_eq!((b.x0, b.y0, b.x1, b.y1), (-12., 2., -4., 8.));
}
