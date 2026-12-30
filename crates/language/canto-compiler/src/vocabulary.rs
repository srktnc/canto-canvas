//! Completion vocabulary and conservative property suggestions.
pub const TAGS: &[&str] = &[
    "Window",
    "Row",
    "Box",
    "Text",
    "Button",
    "Slider",
    "Image",
    "Viewport3D",
    "Canvas",
    "ProjectedScene",
    "Component",
    "Include",
    "Prop",
    "Slot",
    "Fill",
    "Style",
    "Circle",
    "Ellipse",
    "Path",
    "Rect",
];
pub const ATTRIBUTES: &[&str] = &[
    "name",
    "type",
    "props",
    "fields",
    "theme",
    "prefix",
    "bind-checked",
    "bind-value",
    "id",
    "class",
    "src",
    "style",
    "on-click",
    "on-slide",
    "each",
    "if",
    "key",
    "disabled",
    "role",
    "aria-label",
    "aria-description",
    "aria-hidden",
    "aria-live",
    "aria-labelledby",
    "aria-describedby",
    "aria-expanded",
    "alt",
    "tabindex",
    "draggable",
    "dropzone",
];
pub fn properties() -> impl Iterator<Item = &'static str> {
    include_str!("properties.txt").lines()
}
fn close(a: &[u8], b: &[u8]) -> bool {
    if a.len().abs_diff(b.len()) > 1 || a == b {
        return false;
    }
    let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if a.len() != b.len() {
        let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
        short[i..] == long[i + 1..]
    } else {
        a[i + 1..] == b[i + 1..]
            || i + 1 < a.len() && a[i] == b[i + 1] && a[i + 1] == b[i] && a[i + 2..] == b[i + 2..]
    }
}
pub fn suggest_property(name: &str) -> Option<&'static str> {
    if name.starts_with("--") || !name.is_ascii() || properties().any(|p| p == name) {
        return None;
    }
    let mut choices = properties().filter(|p| close(name.as_bytes(), p.as_bytes()));
    let candidate = choices.next()?;
    choices.next().is_none().then_some(candidate)
}
