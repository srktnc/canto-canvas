//! Studio's editable source subset. Reject unrepresented structure or rules
//! instead of flattening an arbitrary runtime stylesheet on the next export.
use super::*;
use cssparser::{Delimiter, ParseError, Parser};
use std::collections::BTreeMap;

pub fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

type Rules<'a> = BTreeMap<&'a str, &'a str>;

fn contents<'a>(p: &mut Parser<'a>) -> Result<&'a str, ParseError<()>> {
    let start = p.position();
    p.expect_no_error_token()?;
    Ok(p.slice_from(start).trim())
}
fn blocks(s: &str) -> Result<Rules<'_>, String> {
    let mut p = Parser::new(s);
    let mut out = Rules::new();
    while !p.is_exhausted() {
        let start = p.position();
        let head = p
            .parse_until_before(Delimiter::CurlyBracketBlock, contents)
            .map_err(|_| "Invalid CSS selector")?;
        p.expect_curly_bracket_block()
            .map_err(|_| format!("Expected block after {head}"))?;
        let body = p
            .parse_nested_block(contents)
            .map_err(|_| format!("Invalid block {head}"))?;
        if !p.slice_from(start).ends_with('}') {
            return Err(format!("Unclosed block {head}"));
        }
        if head.is_empty() || out.insert(head, body).is_some() {
            return Err(format!("Empty or duplicate CSS block {head}"));
        }
    }
    Ok(out)
}
fn declarations(s: &str) -> Result<Rules<'_>, String> {
    let mut p = Parser::new(s);
    let mut out = Rules::new();
    while !p.is_exhausted() {
        let start = p.position();
        p.expect_ident().map_err(|_| "Expected a CSS property")?;
        let key = p.slice_from(start).trim();
        p.expect_colon()
            .map_err(|_| format!("Expected ':' after {key}"))?;
        let value = p
            .parse_until_after(Delimiter::Semicolon, contents)
            .map_err(|_| format!("Invalid {key} value"))?;
        if value.is_empty()
            || value.contains("!important")
            || value.contains("url(")
            || out.insert(key, value).is_some()
        {
            return Err(format!("Invalid or duplicate property {key}"));
        }
    }
    Ok(out)
}
fn finish(rules: &Rules<'_>) -> Result<(), String> {
    if let Some((key, _)) = rules.first_key_value() {
        Err(format!("Unsupported or unused CSS: {key}"))
    } else {
        Ok(())
    }
}
fn number(s: &str) -> Result<f32, String> {
    s.trim()
        .parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("Expected a number, got {s}"))
}
fn px(v: &str) -> Result<f32, String> {
    if v.trim() == "0" {
        return Ok(0.);
    }
    number(
        v.trim()
            .strip_suffix("px")
            .ok_or_else(|| format!("Expected px, got {v}"))?,
    )
}
fn parse_curve(easing: &str) -> Result<Option<[f32; 4]>, String> {
    Ok(match easing {
        "linear" => None,
        "ease" => Some([0.25, 0.1, 0.25, 1.]),
        "ease-in" => Some([0.42, 0., 1., 1.]),
        "ease-out" => Some([0., 0., 0.58, 1.]),
        "ease-in-out" => Some([0.42, 0., 0.58, 1.]),
        s => {
            let values = s
                .strip_prefix("cubic-bezier(")
                .and_then(|s| s.strip_suffix(')'))
                .ok_or("Expected linear or cubic-bezier easing")?;
            Some(
                values
                    .split(',')
                    .map(number)
                    .collect::<Result<Vec<_>, _>>()?
                    .try_into()
                    .map_err(|_| "Expected four controls")?,
            )
        }
    })
}
fn keys(layer: &mut Layer, animation: &str, css: &mut Rules<'_>) -> Result<(), String> {
    let fields = animation.split_whitespace().collect::<Vec<_>>();
    let [name, "3s", controls @ .., "infinite"] = fields.as_slice() else {
        return Err("Expected a 3s infinite position track".into());
    };
    let easing = controls.join(" ");
    layer.easing = parse_curve(&easing)?;
    if !identifier(name) {
        return Err("Invalid keyframe name".into());
    }
    let body = css
        .remove(format!("@keyframes {name}").as_str())
        .ok_or_else(|| format!("Missing or shared @keyframes {name}"))?;
    let stops = blocks(body)?;
    if stops.is_empty() {
        return Err("Empty keyframes".into());
    }
    for (position, decl) in stops {
        let frame = match position {
            "from" => 0.,
            "to" => END as f32,
            _ => {
                number(
                    position
                        .strip_suffix('%')
                        .ok_or("Expected keyframe percentage")?,
                )? * 3.
            }
        };
        if !(0. ..=END as f32).contains(&frame) || (frame.round() - frame).abs() > 0.001 {
            return Err("Keyframe times must map to whole centiseconds".into());
        }
        let mut props = declarations(decl)?;
        if let Some(local) = props.remove("animation-timing-function") {
            layer.segments.insert(
                frame.round() as u16,
                parse_curve(local)?.unwrap_or(crate::project::LINEAR),
            );
        }
        let (x, y) = props
            .remove("transform")
            .and_then(|s| s.strip_prefix("translate("))
            .and_then(|s| s.strip_suffix(')'))
            .and_then(|s| s.split_once(','))
            .ok_or("Keyframe requires translate(x, y)")?;
        finish(&props)?;
        let point = (layer.x + px(x)?, layer.y + px(y)?);
        if layer.keys.insert(frame.round() as u16, point).is_some() {
            return Err(format!("Duplicate stop at {position}"));
        }
    }
    Ok(())
}
fn layer(
    n: roxmltree::Node<'_, '_>,
    css: &mut Rules<'_>,
    [width, height]: [u16; 2],
) -> Result<Layer, String> {
    let tag = n.tag_name().name();
    if n.tag_name().namespace().is_some() || !matches!(tag, "Text" | "Image" | "Box") {
        return Err(format!("Unsupported layer <{tag}>"));
    }
    if n.children().any(|child| !child.is_text()) {
        return Err("Only flat layers are editable".into());
    }
    if n.attributes().any(|a| {
        a.namespace().is_some()
            || !(matches!(
                a.name(),
                "id" | "data-name" | "data-group" | "data-bind" | "data-link"
            ) || a.name() == "src" && tag == "Image")
    }) {
        return Err(format!("Unsupported attribute on <{tag}>"));
    }
    let text = n.text().unwrap_or_default();
    if tag != "Text" && !text.trim().is_empty() {
        return Err("Only Text can contain a string".into());
    }
    if text.contains(['{', '}']) || text.trim() != text && tag == "Text" {
        return Err("Layer text must be literal and trimmed".into());
    }
    let id = n
        .attribute("id")
        .filter(|id| identifier(id))
        .ok_or("Expected a simple layer ID")?;
    let body = css
        .remove(format!("#{id}").as_str())
        .ok_or_else(|| format!("Missing rule for #{id}"))?;
    let mut p = declarations(body)?;
    if p.remove("position") != Some("absolute") {
        return Err(format!("#{id} needs position: absolute"));
    }
    let mut rect = [0.; 4];
    let mut pixels = [false; 4];
    for (i, (key, basis)) in [
        ("left", width),
        ("top", height),
        ("width", width),
        ("height", height),
    ]
    .into_iter()
    .enumerate()
    {
        let v = p
            .remove(key)
            .ok_or_else(|| format!("Missing {key} on #{id}"))?;
        rect[i] = if let Some(n) = v.strip_suffix('%') {
            let pct = n
                .parse::<f64>()
                .map_err(|_| format!("Invalid percentage {n}"))?;
            let absolute = (pct * f64::from(basis) / 100.) as f32;
            if !absolute.is_finite() {
                return Err("Percentage out of range".into());
            }
            absolute
        } else {
            pixels[i] = true;
            px(v)?
        };
    }
    let mut l = Layer::new(n.attribute("data-name").unwrap_or(id), rect, "transparent");
    l.id = Some(id.into());
    if let Some(path) = n.attribute("data-group") {
        l.groups = path
            .split('/')
            .map(|v| v.parse().map_err(|_| "Invalid group ID"))
            .collect::<Result<_, _>>()?;
    }
    l.link = n
        .attribute("data-link")
        .map(str::parse)
        .transpose()
        .map_err(|_| "Invalid appearance link")?;
    l.binding = n.attribute("data-bind").map(Binding::parse).transpose()?;
    l.shadow = p.remove("box-shadow").map(String::from);
    l.pixels = pixels;
    l.hidden = match p.remove("display") {
        Some("none") => true,
        None => false,
        _ => return Err("Only display: none can hide a layer".into()),
    };
    l.radius = px(p.remove("border-radius").unwrap_or("0"))?;
    l.opacity = number(p.remove("opacity").unwrap_or("1"))?;
    l.clip = p.remove("clip-path").map(String::from);
    match tag {
        "Box" => {
            l.color = p.remove("background").unwrap_or("transparent").into();
        }
        "Text" => {
            l.text = Some(text.into());
            l.color = p.remove("color").unwrap_or("#ffffff").into();
            l.size = px(p.remove("font-size").unwrap_or("14px"))?;
            l.weight = number(p.remove("font-weight").unwrap_or("450"))?;
            l.serif = Some(match p.remove("font-family") {
                Some("serif") => true,
                None | Some("sans-serif") => false,
                _ => return Err("Only serif and sans-serif are editable".into()),
            });
        }
        "Image" => {
            if p.remove("object-fit") != Some("cover") {
                return Err("Images need object-fit: cover".into());
            }
            let src = n.attribute("src").unwrap_or("");
            let index = src
                .strip_prefix("asset")
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|n| *n < 128)
                .ok_or("Image src must be asset0 to asset127")?;
            if src != format!("asset{index}") {
                return Err("Non-canonical asset index".into());
            }
            l.asset = Some(index);
        }
        _ => unreachable!(),
    }
    if let Some(animation) = p.remove("animation") {
        keys(&mut l, animation, css)?;
    }
    finish(&p)?;
    Ok(l)
}
impl Project {
    pub fn from_sources(xml: &str, stylesheet: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
        let root = doc.root_element();
        if !root.has_tag_name("Window")
            || root.tag_name().namespace().is_some()
            || root.attributes().any(|a| {
                a.namespace().is_some() || !matches!(a.name(), "data-boards" | "data-stacks")
            })
        {
            return Err("Expected a Studio <Window> root".into());
        }
        if root
            .children()
            .any(|n| n.is_text() && !n.text().unwrap_or_default().trim().is_empty())
        {
            return Err("Place root text inside a Text layer".into());
        }
        let mut css = blocks(stylesheet)?;
        let mut window = declarations(css.remove("Window").unwrap_or(""))?;
        if window.remove("position").is_some_and(|v| v != "relative")
            || window.remove("overflow").is_some_and(|v| v != "hidden")
        {
            return Err("Window supports only relative position and hidden overflow".into());
        }
        let background = window.remove("background").unwrap_or("transparent").into();
        finish(&window)?;
        let boards = root
            .attribute("data-boards")
            .unwrap_or("640x420 480x420")
            .split_whitespace()
            .map(|v| {
                let (w, h) = v.split_once('x').ok_or("Expected width x height")?;
                Ok([
                    w.parse().map_err(|_| "Invalid board width")?,
                    h.parse().map_err(|_| "Invalid board height")?,
                ])
            })
            .collect::<Result<Vec<_>, String>>()?;
        let base = *boards.first().ok_or("Missing artboard")?;
        let mut stacks = BTreeMap::new();
        for spec in root
            .attribute("data-stacks")
            .unwrap_or_default()
            .split_whitespace()
        {
            let parts = spec.split(':').collect::<Vec<_>>();
            let [id, axis @ ("row" | "column"), gap] = parts.as_slice() else {
                return Err("Invalid stack".into());
            };
            let stack = Stack {
                column: *axis == "column",
                gap: gap.parse().map_err(|_| "Invalid stack gap")?,
            };
            if stacks
                .insert(id.parse().map_err(|_| "Invalid stack group")?, stack)
                .is_some()
            {
                return Err("Duplicate stack".into());
            }
        }
        let mut layers = vec![];
        for n in root.children().filter(|n| n.is_element()) {
            if layers.len() >= 128 {
                return Err("128 layer limit".into());
            }
            layers.push(layer(n, &mut css, base)?);
        }
        finish(&css)?;
        let mut project = Project {
            layers,
            background,
            boards,
            stacks,
        };
        project.reflow();
        project.view()?;
        Ok(project)
    }
    pub fn read_assets(&self, path: &Path) -> Result<Vec<Vec<u8>>, String> {
        let Some(last) = self.layers.iter().filter_map(|l| l.asset).max() else {
            return Ok(vec![]);
        };
        if last >= 128 {
            return Err("Invalid image index".into());
        }
        (0..=last)
            .map(|i| {
                let png = path.with_file_name(format!("asset{i}.png"));
                let svg = path.with_file_name(format!("asset{i}.svg"));
                if png.exists() && svg.exists() {
                    return Err(format!("Ambiguous asset{i}.png and .svg"));
                }
                fs::read(if png.is_file() { png } else { svg })
                    .map_err(|e| format!("Cannot read asset{i}: {e}"))
            })
            .collect()
    }
    pub fn read(path: &Path) -> Result<Self, String> {
        let read = |p: &Path| fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        match ext {
            "rjx" => Self::from_poster(&read(path)?),
            "canto" => {
                let mut project: Self =
                    serde_json::from_str(&read(path)?).map_err(|e| e.to_string())?;
                project.validate_structure()?;
                project.reflow();
                Ok(project)
            }
            "ui" | "css" => {
                let (xml, css) = if ext == "ui" {
                    let pair = path.with_extension("css");
                    (
                        path.to_owned(),
                        if pair.is_file() {
                            pair
                        } else {
                            path.with_file_name("style.css")
                        },
                    )
                } else {
                    let pair = path.with_extension("ui");
                    (
                        if pair.is_file() {
                            pair
                        } else {
                            path.with_file_name("view.ui")
                        },
                        path.to_owned(),
                    )
                };
                Self::from_sources(&read(&xml)?, &read(&css)?)
            }
            _ => Err("Open a .canto, .ui or .css file".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_round_trip_preserves_identity_visibility_and_motion() {
        let mut p = Project::default();
        p.layers[5].text = Some("A < B & C".into());
        p.layers[5].id = Some("headline".into());
        p.layers[5].name = "Headline \"Title\"".into();
        p.layers[3].hidden = true;
        let (xml, css) = p.source();
        let restored = Project::from_sources(&xml, &css).unwrap();
        assert_eq!(restored.layers.len(), 7);
        assert!(restored.layers[3].hidden);
        assert_eq!(restored.layers[5].name, p.layers[5].name);
        assert_eq!(restored.layers[5].text, p.layers[5].text);
        assert_eq!(restored.layers[5].id.as_deref(), Some("headline"));
        assert_eq!(restored.layers[0].bounds(75).y, 46.);
        assert_eq!(restored.layers[1].clip, p.layers[1].clip);
        assert_eq!(restored.background, p.background);
        assert_eq!(restored.source(), (xml, css));
    }
    #[test]
    fn preserve_pixel_and_percentage_dimensions() {
        let xml = "<Window><Box id='card'/></Window>";
        let css = "#card { position:absolute; left:10%; top:20px; width:50%; height:200px; background:#ffffff; }";
        let p = Project::from_sources(xml, css).unwrap();
        let mut view = p.view().unwrap();
        view.try_layout(480., 420.).unwrap();
        let b = view.get("card").unwrap().bounds;
        assert_eq!((b.x, b.y, b.w, b.h), (48., 20., 240., 200.));
        for extra in [
            "padding:1px",
            "animation:bounce 2s ease-out",
            "transform:scale(2)",
            "opacity:2",
            "width:60%",
        ] {
            assert!(
                Project::from_sources(xml, &css.replace('}', &format!("{extra}; }}"))).is_err(),
                "{extra}"
            );
        }
        assert!(Project::from_sources(xml, &format!("{css} .extra{{color:blue}}")).is_err());
        assert!(Project::from_sources(&xml.replace("id=", "class="), css).is_err());
        assert!(Project::from_sources("<Window><Box><Text/></Box></Window>", css).is_err());
    }
}

/// Values borrow the original CSS source, including all multibyte offsets.
pub fn next_value(css: &str, id: &str, after: usize) -> Option<std::ops::Range<usize>> {
    let rules = blocks(css).ok()?;
    let body = rules.get(format!("#{id}").as_str())?;
    let fields = declarations(body).ok()?;
    let spans = fields.values().map(|value| {
        let offset = value.as_ptr() as usize - css.as_ptr() as usize;
        offset..offset + value.len()
    });
    spans.min_by_key(|r| (r.start < after, r.start))
}

#[test]
fn probe_291_css_values() {
    let css = "/* 🎨 */ #title2 { color: blue; } #title { width: 45px; color: red; }";
    let width = next_value(css, "title", 0).unwrap();
    assert_eq!(&css[width.clone()], "45px");
    let color = next_value(css, "title", width.end).unwrap();
    assert_eq!(&css[color.clone()], "red");
    assert_eq!(next_value(css, "title", color.end), Some(width));
    assert!(next_value(css, "missing", 0).is_none());
    let (_, css) = Project::default().source();
    assert!(next_value(&css, "layer3", 0).is_some());
    super::authoring::measure(291, "css_value_navigation", || {
        next_value(&css, "layer3", 0)
    });
}

pub fn layer_at(css: &str, at: usize) -> Option<String> {
    blocks(css).ok()?.into_iter().find_map(|(selector, body)| {
        let start = selector.as_ptr() as usize - css.as_ptr() as usize;
        let end = body.as_ptr() as usize - css.as_ptr() as usize + body.len();
        (start <= at && at <= end)
            .then(|| selector.strip_prefix('#').map(str::to_owned))
            .flatten()
    })
}

impl Project {
    /// Reopen the unbound, static Studio poster grammar. Only the two source
    /// sections written by Studio can be mapped back without dropping logic.
    fn from_poster(input: &str) -> Result<Self, String> {
        let unsupported =
            || "Expected a static Studio Postcard RJX export without bindings".to_string();
        let (view, css) = input
            .trim()
            .strip_prefix("component Postcard {\n    view {\n")
            .and_then(|s| s.strip_suffix("    }\n}"))
            .and_then(|s| s.split_once("\n    }\n    style {\n"))
            .ok_or_else(unsupported)?;
        canto_canvas::compiler::compile_rjx(input)?;
        let mut rules = blocks(css)?;
        let mut root = declarations(rules.remove(".postcard").ok_or_else(unsupported)?)?;
        let mut dimension = |key: &str| {
            root.remove(key)
                .and_then(|v| v.strip_suffix("px"))
                .and_then(|v| v.parse::<u16>().ok())
                .ok_or_else(unsupported)
        };
        let (w, h) = (dimension("width")?, dimension("height")?);
        let mut stylesheet = String::from("Window {");
        for (key, value) in root {
            stylesheet.push_str(&format!("{key}:{value};"));
        }
        stylesheet.push('}');
        for (selector, body) in rules {
            let id = selector
                .strip_prefix(".postcard-")
                .filter(|s| identifier(s))
                .ok_or_else(unsupported)?;
            stylesheet.push_str(&format!("\n#{id} {{{body}}}"));
        }
        let mut xml = view
            .strip_prefix("<Box class=\"postcard\">")
            .and_then(|v| v.strip_suffix("</Box>"))
            .ok_or_else(unsupported)?
            .to_owned();
        let doc = roxmltree::Document::parse(view).map_err(|e| e.to_string())?;
        let offset = "<Box class=\"postcard\">".len();
        let replacements = doc
            .root_element()
            .children()
            .filter(|n| n.is_element())
            .map(|n| {
                let class = n.attribute_node("class").ok_or_else(unsupported)?;
                let name = class
                    .value()
                    .strip_prefix("postcard-")
                    .filter(|s| identifier(s))
                    .ok_or_else(unsupported)?;
                Ok((
                    class.range().start - offset..class.range().end - offset,
                    format!("id=\"{name}\""),
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        for (range, id) in replacements.into_iter().rev() {
            xml.replace_range(range, &id);
        }
        let xml = format!("<Window data-boards=\"{w}x{h}\">{xml}</Window>");
        let result = Self::from_sources(&xml, &stylesheet)?;
        result.view()?;
        Ok(result)
    }
}
#[test]
fn probe_372_reopen() {
    let p = Project::default();
    let src = p.rjx_poster().unwrap();
    let result = Project::from_poster(&src).unwrap();
    assert_eq!(result.layers.len(), p.layers.len());
    assert_eq!(result.boards[0], p.boards[0]);
    assert_eq!(result.rjx_poster().unwrap(), src);
    assert!(Project::from_poster(&src.replace("view {", "prop name: String; view {")).is_err());
    super::authoring::measure(372, "reopen_rjx_poster", || {
        Project::from_poster(&src).unwrap()
    });
}
