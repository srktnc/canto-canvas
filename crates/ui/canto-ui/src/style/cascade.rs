use super::*;

const UNLAYERED: usize = usize::MAX;
const MAX_BRANCHES: usize = 4096;

fn anchored(parts: &[Part]) -> bool {
    parts.iter().any(|p| p.raw == "&" || anchored(&p.children))
}

// Count all tokens, including selector-function arguments, before duplicating
// the parent. Repeated anchors must not grow past the selector budget.
fn substitute(
    parts: &[Part],
    parent: &[Part],
    depth: usize,
    budget: &mut usize,
) -> Result<Vec<Part>, String> {
    if depth > 64 {
        return Err("nested selector too deep".into());
    }
    let mut out = Vec::new();
    for p in parts {
        if p.raw == "&" && !parent.is_empty() {
            out.extend(substitute(parent, &[], depth, budget)?);
        } else {
            *budget = budget.checked_sub(1).ok_or("nested selector too long")?;
            out.push(Part {
                location: p.location,
                raw: p.raw.clone(),
                children: if p.children.is_empty() {
                    vec![]
                } else {
                    substitute(&p.children, parent, depth + 1, budget)?
                },
            });
        }
    }
    Ok(out)
}

// Nested rules are expanded before matching. Preserve runs of declarations
// on both sides of a nested block so equal-specificity source order survives.
fn combine(parents: &[Vec<Part>], head: &[Part]) -> Result<Vec<Vec<Part>>, String> {
    // Every & denotes the whole parent list. Using :is() keeps the maximum
    // specificity and lets repeated anchors select distinct parent branches.
    let grouped;
    let parents = if parents.len() > 1 {
        let location = parents[0][0].location;
        let mut members = Vec::new();
        let mut budget = MAX_BRANCHES;
        for selector in parents {
            if !members.is_empty() {
                budget = budget.checked_sub(1).ok_or("nested selector too long")?;
                members.push(Part {
                    raw: ",".into(),
                    children: vec![],
                    location,
                });
            }
            members.extend(substitute(selector, &[], 0, &mut budget)?);
        }
        grouped = [vec![
            Part {
                raw: ":".into(),
                children: vec![],
                location,
            },
            Part {
                raw: "is(".into(),
                children: members,
                location,
            },
        ]];
        grouped.as_slice()
    } else {
        parents
    };
    let mut out = vec![];
    for child in head.split(|p| p.raw == ",") {
        let child = trim(child);
        if child.is_empty() {
            return Err("missing nested selector".into());
        }
        let anchored = anchored(child);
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
                    location: child[0].location,
                    raw: " ".into(),
                    children: vec![],
                });
            }
            let mut budget = MAX_BRANCHES
                .checked_sub(parts.len())
                .ok_or("nested selector too long")?;
            parts.extend(substitute(child, parent, 0, &mut budget)?);
            out.push(parts);
        }
    }
    Ok(out)
}
impl Sheet {
    fn layer(&mut self, mut parent: usize, parts: &[Part]) -> Result<usize, String> {
        for component in trim(parts).split(|p| p.raw == ".") {
            let [name] = component else {
                return Err("expected layer name".into());
            };
            let mut parser = cssparser::Parser::new(&name.raw);
            let name = parser
                .expect_ident()
                .map_err(|_| "expected layer identifier")?
                .to_string();
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "default"
            ) {
                return Err("reserved layer name".into());
            }
            let key = (parent, name);
            parent = if let Some(id) = self.layers.get(&key) {
                *id
            } else {
                let id = self.new_layer(parent)?;
                self.layers.insert(key, id);
                id
            };
        }
        Ok(parent)
    }

    fn new_layer(&mut self, parent: usize) -> Result<usize, String> {
        let mut path = self.layer_paths.get(parent).cloned().unwrap_or_default();
        if path.len() >= 64 {
            return Err("layer hierarchy too deep".into());
        }
        let id = self.layer_paths.len();
        path.push(id);
        self.layer_paths.push(path);
        Ok(id)
    }

    // Children precede declarations directly in their parent. Rank once after
    // parsing so reopening an earlier layer cannot change sibling precedence.
    pub(super) fn rank_layers(&mut self) {
        let mut paths = std::mem::take(&mut self.layer_paths);
        self.layers = HashMap::new();
        for path in &mut paths {
            path.push(UNLAYERED);
        }
        let mut order: Vec<_> = (0..paths.len()).collect();
        order.sort_unstable_by_key(|&id| &paths[id]);
        let mut ranks = vec![0; paths.len()];
        for (rank, id) in order.into_iter().enumerate() {
            ranks[id] = rank;
        }
        for rule in &mut self.rules {
            if rule.layer != UNLAYERED {
                rule.layer = ranks[rule.layer];
            }
        }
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
                        self.layer(layer, name)?;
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
                        if selector.live {
                            return Err("interactive generated content unsupported".into());
                        }
                        selector.specificity[2] += 1;
                    } else if declarations.iter().any(|d| d.name == "content") {
                        return Err("content requires ::before or ::after".into());
                    }
                    selector.prepare(&declarations);
                    self.live |= selector.live;
                    self.complex_states |= selector.live && !selector.simple_subject();
                    if selector.nonlocal {
                        if selector.ancestor_subject() {
                            self.scan_ancestors = true;
                        } else if selector.sibling_subject() {
                            self.scan_siblings = true;
                        } else {
                            self.scan_tree = true;
                        }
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
                    let id = if trim(&head[1..]).is_empty() {
                        self.new_layer(layer)?
                    } else {
                        self.layer(layer, &head[1..])?
                    };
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
    pub(super) fn applicable<'a>(
        &'a self,
        inline: &'a [Decl],
        indices: &[usize],
        ctx: Context,
        scopes: Option<&Scope>,
        parent: Option<&Style>,
    ) -> Vec<(State, &'a Decl)> {
        let mut props = vec![];
        for &i in indices {
            let rule = &self.rules[i];
            if rule.guards.iter().all(|(container, q)| {
                if *container {
                    q.in_container(scopes, ctx, parent)
                } else {
                    q.matches(ctx.viewport, ctx.dark)
                }
            }) {
                for d in &rule.props {
                    props.push((rule.selector.state, d, rule.layer, false))
                }
            }
        }
        props.extend(inline.iter().map(|d| (State::Base, d, UNLAYERED, true)));
        props.sort_by_key(|(_, d, layer, inline)| {
            (
                d.important,
                *inline,
                if d.important {
                    usize::MAX - *layer
                } else {
                    *layer
                },
            )
        });
        let mut out = Vec::<(State, &Decl, usize, bool)>::with_capacity(props.len());
        for (state, d, layer, inline) in props {
            if d.value.len() == 1 && d.value[0].raw == "revert-layer" {
                out.retain(|(s, v, l, local)| {
                    *s != state
                        || *l != layer
                        || *local != inline
                        || !super::wide::resets(&d.name, &v.name)
                });
            } else {
                out.push((state, d, layer, inline));
            }
        }
        out.into_iter().map(|(s, d, _, _)| (s, d)).collect()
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
