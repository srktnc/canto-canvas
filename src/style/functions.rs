//! Expand local, untyped CSS functions into tokens before value computation.
use super::{Part, css, trim};
use std::collections::HashMap;
type Definitions<'a> = HashMap<&'a str, (Vec<&'a str>, Vec<Part>)>;

pub(super) fn expand(tokens: &[Part]) -> Result<Vec<Part>, String> {
    let mut functions = Definitions::new();
    let mut keep = vec![];
    let mut input = tokens;
    while let Some((first, rest)) = input.split_first() {
        if first.raw != "@function" {
            keep.push(first.clone());
            input = rest;
            continue;
        }
        let [name, rest @ ..] = trim(rest) else {
            return Err("missing CSS function".into());
        };
        if !name.raw.starts_with("--") || !name.raw.ends_with('(') {
            return Err("function names start with --".into());
        }
        let mut names = vec![];
        for arg in name.children.split(|p| p.raw == ",") {
            let [arg] = trim(arg) else {
                return Err("expected a function parameter".into());
            };
            if !arg.raw.starts_with("--") || names.contains(&arg.raw.as_str()) {
                return Err("invalid CSS function parameter".into());
            }
            names.push(arg.raw.as_str())
        }
        let [body, rest @ ..] = trim(rest) else {
            return Err("expected CSS function body".into());
        };
        if body.raw != "{" {
            return Err("expected CSS function body".into());
        }
        let mut declarations = css::declarations(&body.children)?;
        if declarations.len() != 1 || declarations[0].name != "result" {
            return Err("expected a single result declaration".into());
        }
        functions.insert(&name.raw, (names, declarations.remove(0).value));
        input = rest;
    }
    substitute(&keep, &functions, &[], 0, &mut 65_536)
}
fn substitute(
    input: &[Part],
    defs: &Definitions<'_>,
    args: &[(&str, &[Part])],
    depth: usize,
    budget: &mut usize,
) -> Result<Vec<Part>, String> {
    let mut out = vec![];
    if depth > 64 {
        return Err("CSS function recursion limit".into());
    }
    for t in input {
        *budget = budget
            .checked_sub(1)
            .ok_or("CSS function expansion limit")?;
        if t.raw == "var("
            && let [arg] = trim(&t.children)
            && let Some((_, replacement)) = args.iter().find(|(k, _)| *k == arg.raw)
        {
            *budget = budget
                .checked_sub(replacement.len())
                .ok_or("CSS function expansion limit")?;
            out.extend_from_slice(replacement);
            continue;
        }
        let children = substitute(&t.children, defs, args, depth + 1, budget)?;
        if let Some((params, body)) = defs.get(t.raw.as_str()) {
            let values = children
                .split(|p| p.raw == ",")
                .map(trim)
                .collect::<Vec<_>>();
            if values.len() != params.len() || values.iter().any(|v| v.is_empty()) {
                return Err(format!("wrong number of arguments to {}", t.raw));
            }
            let scope = params.iter().copied().zip(values).collect::<Vec<_>>();
            out.extend(substitute(body, defs, &scope, depth + 1, budget)?)
        } else {
            out.push(Part {
                location: t.location,
                raw: t.raw.clone(),
                children,
            })
        }
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use crate::ui::Ui;
    #[test]
    fn function_parameters_resolve_in_caller_context() {
        let mut ui = Ui::parse(
            "<Box><Item/></Box>",
            "
            @function --times(--unit,--n) { result: calc(var(--unit) * var(--n)); }
            @function --quad(--v) { result: --times(var(--v),4); }
            Box { --gap: 3px; } Item {width: --quad(var(--gap)); height:--times(1em,2);}
        ",
        )
        .unwrap();
        ui.try_layout(200., 100.).unwrap();
        let r = ui.elements()[1].bounds;
        assert_eq!((r.w, r.h), (12., 28.));
        assert!(
            Ui::parse(
                "<Box/>",
                "@function --a(--x){result:--a(var(--x))} Box{height:--a(1px)}"
            )
            .is_err()
        );
    }
}
