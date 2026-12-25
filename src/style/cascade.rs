use super::*;

const UNLAYERED: usize = usize::MAX;
const MAX_BRANCHES: usize = 4096;

// Nested rules are expanded before matching. Preserve runs of declarations
// on both sides of a nested block so equal-specificity source order survives.
fn combine(parents: &[Vec<Part>], head: &[Part]) -> Result<Vec<Vec<Part>>, String> {
    let mut out = vec![];
    for child in head.split(|p| p.raw == ",") {
        let child = trim(child);
        if child.is_empty() {
            return Err("missing nested selector".into());
        }
        let anchored = child.iter().any(|p| p.raw == "&");
        if parents.is_empty() {
            if anchored {
                return Err("& requires a parent selector".into());
            }
            out.push(child.to_vec());
            continue;
        }
        for parent in parents {
            if out.len() >= MAX_BRANCHES {
                return Err("too many nested selector combinations".into());
            }
            let mut parts = vec![];
            if !anchored {
                parts.extend_from_slice(parent);
                parts.push(Part {
                    raw: " ".into(),
                    children: vec![],
                });
            }
            for p in child {
                if p.raw == "&" {
                    parts.extend_from_slice(parent)
                } else {
                    parts.push(p.clone())
                }
                if parts.len() > MAX_BRANCHES {
                    return Err("nested selector too long".into());
                }
            }
            out.push(parts);
        }
    }
    Ok(out)
}
impl Sheet {
    fn layer(&mut self, parts: &[Part]) -> Result<usize, String> {
        let [name] = trim(parts) else {
            return Err("expected layer name".into());
        };
        let next = self.layers.len();
        Ok(*self.layers.entry(name.raw.clone()).or_insert(next))
    }
    pub(super) fn collect(
        &mut self,
        mut input: &[Part],
        guards: &[(bool, Query)],
        parents: &[Vec<Part>],
        layer: usize,
    ) -> Result<(), String> {
        let mut declarations = Vec::new();
        loop {
            input = trim(input);
            let pos = input
                .iter()
                .position(|p| matches!(p.raw.as_str(), "{" | ";"));
            let head = trim(&input[..pos.unwrap_or(input.len())]);
            let block = pos.is_some_and(|i| input[i].raw == "{");
            if !block && !head.is_empty() {
                if head[0].raw == "@layer" {
                    for name in head[1..].split(|p| p.raw == ",") {
                        self.layer(name)?;
                    }
                } else {
                    if parents.is_empty() {
                        return Err(format!("expected CSS rule, got {}", serialize(head)));
                    }
                    declarations.extend(css::declarations(head)?);
                }
            }
            if (block || pos.is_none()) && !declarations.is_empty() {
                for selector in parents {
                    let mut subject = selector.as_slice();
                    let mut generated = None;
                    if let [prefix @ .., a, b, name] = subject
                        && a.raw == ":"
                        && b.raw == ":"
                        && matches!(name.raw.as_str(), "before" | "after")
                    {
                        if !guards.is_empty() {
                            return Err("generated nodes require unconditional rules".into());
                        }
                        subject = prefix;
                        generated = Some(name.raw == "before");
                        self.has_generated = true;
                    }
                    let mut selector = Selector::parse(subject)?;
                    if generated.is_some() {
                        if selector.state != State::Base {
                            return Err("interactive generated content unsupported".into());
                        }
                        selector.specificity[2] += 1;
                    } else if declarations.iter().any(|d| d.name == "content") {
                        return Err("content requires ::before or ::after".into());
                    }
                    self.rules.push(Rule {
                        selector,
                        generated,
                        props: declarations.clone(),
                        guards: guards.to_vec(),
                        layer,
                    });
                }
                declarations.clear();
            }
            let Some(i) = pos else { break };
            let body = &input[i].children;
            input = &input[i + 1..];
            if !block {
                continue;
            }
            let name = head.first().ok_or("missing selector")?.raw.as_str();
            match name {
                "@keyframes" => {
                    let [key] = trim(&head[1..]) else {
                        return Err("expected animation name".into());
                    };
                    let source = serialize(body);
                    if [
                        "var(",
                        "em",
                        "vw",
                        "vh",
                        "vi",
                        "vb",
                        "vmin",
                        "vmax",
                        "cq",
                        "light-dark(",
                        "currentcolor",
                    ]
                    .iter()
                    .any(|k| source.to_lowercase().contains(k))
                    {
                        self.frames.remove(&key.raw);
                        self.deferred.insert(key.raw.clone(), body.to_vec());
                    } else {
                        self.deferred.remove(&key.raw);
                        self.frames
                            .insert(key.raw.clone(), Keyframes::from_parts(body)?);
                    }
                }
                "@layer" => {
                    if layer != UNLAYERED {
                        return Err("layer hierarchy unsupported".into());
                    }
                    let id = self.layer(&head[1..])?;
                    self.collect(body, guards, parents, id)?;
                }
                "@media" | "@container" | "@supports" => {
                    let mut nested = guards.to_vec();
                    nested.push((
                        name == "@container",
                        if name == "@container" {
                            Query::container(&head[1..])?
                        } else {
                            Query::parse(&head[1..], name == "@supports")?
                        },
                    ));
                    self.collect(body, &nested, parents, layer)?;
                }
                _ if name.starts_with('@') => return Err(format!("unsupported at-rule {name}")),
                _ => {
                    let combined = combine(parents, head)?;
                    self.collect(body, guards, &combined, layer)?;
                }
            }
        }
        Ok(())
    }

    /// The layer order reverses for !important. Rule order already contains
    /// specificity and source order; the stable sort preserves both.
    pub(super) fn applicable(
        &self,
        indices: &[usize],
        ctx: Context,
        scopes: Option<&Scope>,
    ) -> Vec<(State, &Decl)> {
        let mut props = vec![];
        for &i in indices {
            let rule = &self.rules[i];
            if rule.guards.iter().all(|(container, q)| {
                if *container {
                    q.in_container(scopes, ctx)
                } else {
                    q.matches(ctx.viewport, ctx.dark)
                }
            }) {
                for d in &rule.props {
                    props.push((rule.selector.state, d, rule.layer))
                }
            }
        }
        props.sort_by_key(|(_, d, layer)| {
            (
                d.important,
                if d.important {
                    usize::MAX - *layer
                } else {
                    *layer
                },
            )
        });
        let mut out = Vec::<(State, &Decl, usize)>::with_capacity(props.len());
        for (state, d, layer) in props {
            if d.value.len() == 1 && d.value[0].raw == "revert-layer" {
                out.retain(|(s, v, l)| *s != state || v.name != d.name || *l != layer);
            } else {
                out.push((state, d, layer));
            }
        }
        out.into_iter().map(|(s, d, _)| (s, d)).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::Ui;
    #[test]
    fn nested_queries_and_reversed_layer_priority() {
        let css = r#"
            @layer base, app;
            @layer app {
                Window {
                    width: 100px;
                    > .item, .ghost { height: 20px !important; width: 22px; }
                    &.ok { @media (min-width: 300px) { & > Text {width:45px} } }
                }
            }
            @layer base { #child { height: 30px !important; width:60px; } }
            Text { height: 40px !important; }
        "#;
        let mut ui = Ui::parse(
            "<Window class='ok'><Text class='item' id='child'/></Window>",
            css,
        )
        .unwrap();
        ui.try_layout(200., 100.).unwrap();
        let r = ui.elements()[1].bounds;
        assert_eq!((r.w, r.h), (22., 30.));
        ui.try_layout(400., 100.).unwrap();
        assert_eq!(ui.elements()[1].bounds.w, 45.);
    }
    #[test]
    fn revert_layer_and_nested_order() {
        let mut ui=Ui::parse("<Window><Text/></Window>",
            "@layer a{Text{width:24px}} @layer b {Text{width:30px;width:revert-layer}} Text{height:10px; &{height:20px} height:30px}").unwrap();
        ui.try_layout(200., 100.).unwrap();
        let r = ui.elements()[1].bounds;
        assert_eq!((r.w, r.h), (24., 30.));
    }
}
