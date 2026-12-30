//! Retain only declared query containers, sharing outer scopes between children.
use super::{Style, number};
use std::sync::Arc;
use taffy::{
    Contain, Overflow, Position,
    prelude::{auto, length},
};

#[derive(Default)]
pub(super) struct Containment {
    names: String,
    axes: u8,
    intrinsic: [Option<f32>; 2],
    size: u8,
    pub ancestors: Option<Arc<Scope>>,
}

pub(super) struct Scope {
    pub names: String,
    pub vars: super::Vars,
    pub axes: u8,
    pub size: (f32, f32),
    pub outer: Option<Arc<Scope>>,
}

impl Scope {
    pub fn for_child(parent: &Style, size: (f32, f32)) -> Option<Arc<Self>> {
        let c = &parent.containment;
        if c.axes == 0 && c.names.is_empty() {
            return c.ancestors.clone();
        }
        Some(Arc::new(Self {
            names: c.names.clone(),
            vars: if c.names.is_empty() {
                Default::default()
            } else {
                parent.vars.clone()
            },
            axes: c.axes,
            size,
            outer: c.ancestors.clone(),
        }))
    }
    pub fn nearest(current: Option<&Self>, name: Option<&str>, axes: u8) -> Option<(f32, f32)> {
        Self::lookup(current, name, axes).map(|scope| scope.size)
    }
    pub fn lookup<'a>(
        mut current: Option<&'a Self>,
        name: Option<&str>,
        axes: u8,
    ) -> Option<&'a Self> {
        while let Some(scope) = current {
            if scope.axes >= axes
                && name.is_none_or(|n| scope.names.split_whitespace().any(|k| k == n))
            {
                return Some(scope);
            }
            current = scope.outer.as_deref();
        }
        None
    }
}

fn names(value: &str) -> Result<String, String> {
    if value == "none" {
        return Ok(String::new());
    }
    if value.is_empty()
        || value.split_whitespace().any(|s| {
            matches!(s, "none" | "and" | "or" | "not" | "normal" | "default")
                || s.starts_with(|c: char| c.is_ascii_digit())
                || !s
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        })
    {
        return Err(format!("invalid container name {value}"));
    }
    Ok(value.to_owned())
}

fn axes(value: &str) -> Result<u8, String> {
    match value {
        "normal" => Ok(0),
        "inline-size" => Ok(1),
        "size" => Ok(2),
        _ => Err(format!("invalid container type {value}")),
    }
}

fn intrinsic(value: &str) -> Result<Option<f32>, String> {
    if value == "none" {
        Ok(None)
    } else {
        number(value).map(Some)
    }
}

impl Style {
    pub(super) fn set_containment(&mut self, key: &str, value: &str) -> Result<(), String> {
        let c = &mut self.containment;
        match key {
            "container-name" => c.names = names(value)?,
            "container-type" => c.axes = axes(value)?,
            "container" => {
                let (n, t) = value.split_once('/').unwrap_or((value, "normal"));
                c.names = names(n.trim())?;
                c.axes = axes(t.trim())?;
            }
            "contain-intrinsic-size" => {
                let mut items = value.split_whitespace();
                let w = intrinsic(items.next().ok_or("missing intrinsic size")?)?;
                let h = items.next().map(intrinsic).transpose()?.unwrap_or(w);
                if items.next().is_some() {
                    return Err("expected one or two intrinsic lengths".into());
                }
                c.intrinsic = [w, h];
            }
            "contain-intrinsic-width" | "contain-intrinsic-inline-size" => {
                c.intrinsic[0] = intrinsic(value)?
            }
            "contain-intrinsic-height" | "contain-intrinsic-block-size" => {
                c.intrinsic[1] = intrinsic(value)?
            }
            "contain" => {
                c.size = 0;
                self.layout.contain = match value {
                    "strict" => {
                        c.size = 2;
                        Contain::CONTENT
                    }
                    "content" => Contain::CONTENT,
                    "none" => Contain::NONE,
                    _ => {
                        let mut flags = Contain::NONE;
                        let mut seen = Vec::new();
                        for item in value.split_whitespace() {
                            if seen.contains(&item) {
                                return Err(format!("duplicate containment {item}"));
                            }
                            seen.push(item);
                            match item {
                                "layout" => flags |= Contain::LAYOUT,
                                "paint" => flags |= Contain::PAINT,
                                "style" => (),
                                "size" | "inline-size" if c.size == 0 => c.size = axes(item)?,
                                _ => return Err(format!("invalid containment {value}")),
                            }
                        }
                        flags
                    }
                };
            }
            _ => return Err(format!("unknown containment property {key}")),
        }
        Ok(())
    }

    pub(super) fn finish_containment(&mut self) -> Result<(), String> {
        let c = &self.containment;
        let l = &mut self.layout;
        if c.axes != 0 {
            l.contain |= Contain::LAYOUT
        }
        // Taffy handles formatting contexts but has no intrinsic containment.
        // Substitute contained auto dimensions, leaving explicit sizes intact.
        let count = c.axes.max(c.size);
        if count >= 1 && l.size.width == auto() {
            l.size.width = length(c.intrinsic[0].unwrap_or(0.))
        }
        if count >= 2 && l.size.height == auto() {
            l.size.height = length(c.intrinsic[1].unwrap_or(0.))
        }
        if l.contain.contains(Contain::PAINT) {
            if l.overflow.x == Overflow::Visible {
                l.overflow.x = Overflow::Clip
            }
            if l.overflow.y == Overflow::Visible {
                l.overflow.y = Overflow::Clip
            }
        }
        if l.contain != Contain::NONE {
            if l.position == Position::Static {
                l.position = Position::Relative
            }
            self.decoration.set("isolation", "isolate")?;
        }
        Ok(())
    }
}
