//! CSS-wide keywords. The initial values here follow Canto's flex-column
//! defaults. Resolved parent declarations retain px values when inherited.
use super::Style;
pub(super) fn inherited(k: &str) -> bool {
    matches!(
        k,
        "font-size"
            | "font-family"
            | "font-style"
            | "font-weight"
            | "font-variation-settings"
            | "line-height"
            | "letter-spacing"
            | "color-interpolation-filters"
            | "color"
            | "text-align"
            | "writing-mode"
            | "white-space"
            | "overflow-wrap"
            | "direction"
            | "user-select"
    )
}
fn edges(key: &str) -> Option<[&'static str; 4]> {
    Some(match key {
        "margin" => ["margin-top", "margin-right", "margin-bottom", "margin-left"],
        "padding" => [
            "padding-top",
            "padding-right",
            "padding-bottom",
            "padding-left",
        ],
        "inset" => ["top", "right", "bottom", "left"],
        _ => return None,
    })
}

pub(super) fn resets(key: &str, other: &str) -> bool {
    key == other
        || edges(key).is_some_and(|names| names.contains(&other))
        || (key == "all" && other != "direction" && !other.starts_with("--"))
}

// Record after variable and math substitution. A subsequent longhand replaces
// its individual slot, including when a child inherits the whole shorthand.
pub(super) fn remember_edges(style: &mut Style, key: &str, value: &str) {
    let Some(names) = edges(key) else { return };
    let mut words = value.split_whitespace();
    let Some(top) = words.next() else { return };
    let right = words.next().unwrap_or(top);
    let bottom = words.next().unwrap_or(top);
    let left = words.next().unwrap_or(right);
    for (name, v) in names.into_iter().zip([top, right, bottom, left]) {
        style.computed.insert(name.into(), v.into());
    }
}

pub(super) fn resolve(value: String, key: &str, parent: Option<&Style>) -> Result<String, String> {
    match value.as_str() {
        "inherit" | "unset" | "revert" if value == "inherit" || inherited(key) => {
            if let (Some(p), Some(names)) = (parent, edges(key)) {
                let default = if key == "inset" { "auto" } else { "0" };
                return Ok(names
                    .map(|n| p.computed.get(n).map_or(default, String::as_str))
                    .join(" "));
            }
            if let Some(v) = parent.and_then(|p| p.computed.get(key)) {
                return Ok(v.clone());
            }
        }
        "initial" | "unset" | "revert" => (),
        _ => return Ok(value),
    }
    let initial = match key {
        "font-family" => "sans-serif",
        "font-size" => "14px",
        "font-weight" => "450",
        "font-style"
        | "font-variation-settings"
        | "letter-spacing"
        | "white-space"
        | "line-height"
        | "overflow-wrap"
        | "mix-blend-mode" => "normal",
        "text-align" => "left",
        "writing-mode" => "horizontal-tb",
        "view-transition-name" | "view-transition-class" => "none",
        "mask-composite" => "add",
        "color-interpolation-filters" => "linearRGB",
        "color" => "#ffffff",
        "direction" => "ltr",
        "opacity" => "1",
        "display" => "flex",
        "border-collapse" => "separate",
        "table-layout" => "auto",
        "border-spacing" => "0",
        "box-sizing" => "border-box",
        "position" => "static",
        "background" | "background-color" => "transparent",
        "transform"
        | "filter"
        | "clip-path"
        | "box-shadow"
        | "text-shadow"
        | "animation"
        | "transition"
        | "text-decoration"
        | "text-decoration-line"
        | "mask-image"
        | "background-image"
        | "backdrop-filter"
        | "offset-path"
        | "border"
        | "layout-transition" => "none",
        "container-type" => "normal",
        "float" | "clear" | "scrollbar-width" => "none",
        "container"
        | "container-name"
        | "contain"
        | "contain-intrinsic-size"
        | "contain-intrinsic-width"
        | "contain-intrinsic-height"
        | "contain-intrinsic-inline-size"
        | "contain-intrinsic-block-size" => "none",
        "offset-anchor" => "auto",
        "perspective" => "none",
        "transform-style" => "flat",
        "backface-visibility" => "visible",
        "transform-origin" | "perspective-origin" => "center",
        "columns" | "column-count" | "column-width" | "break-before" | "break-after" => "auto",
        "column-fill" => "balance",
        "column-span" => "none",
        "flex-direction" => "column",
        "flex-wrap" => "nowrap",
        "overflow" | "overflow-x" | "overflow-y" => "visible",
        "max-width" | "max-height" => "none",
        "width" | "height" | "min-width" | "min-height" | "z-index" | "inset" | "top" | "left"
        | "bottom" | "right" | "flex-basis" | "user-select" | "isolation" => "auto",
        "text-overflow" => "clip",
        "grid"
        | "grid-template"
        | "grid-template-rows"
        | "grid-template-columns"
        | "grid-template-areas" => "none",
        "gap" | "row-gap" | "column-gap" => "normal",
        "flex-grow" | "flex-shrink" | "border-radius" | "offset-distance" => "0",
        _ if key.starts_with("margin") || key.starts_with("padding") => "0",
        _ => return Err(format!("unspecified Canto initial value for {key}")),
    };
    Ok(initial.into())
}

#[cfg(test)]
mod tests {
    use crate::ui::Ui;
    #[test]
    fn explicit_and_implicit_inheritance() {
        let mut ui = Ui::parse(
            "<Box><Row><Text/></Row></Box>",
            "
        Box {font-size:24px; color:green; direction:rtl}
        Row { width:100px; color: red; color: unset }
        Text {font-size: initial; color: inherit; width:inherit; height:1em; direction:initial}",
        )
        .unwrap();
        ui.try_layout(400., 200.).unwrap();
        let r = ui.elements()[2].bounds;
        assert_eq!((r.w, r.h), (100., 14.));
        assert_eq!(ui.computed(2)["color"], "green");
        assert_eq!(ui.computed(2)["direction"], "ltr");
    }
}
