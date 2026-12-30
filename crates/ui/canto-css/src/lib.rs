//! Tokenize once. Delimiters inside functions, strings and attribute selectors
//! never split a declaration or a selector list.
use cssparser::{ParseError, Parser, Token};
/// Navigation is in document order even when paint and flex order change.
pub trait Subject: Copy {
    fn tag(&self) -> &str;
    fn attr(&self, name: &str) -> Option<&str>;
    fn empty(self) -> bool;
    fn parent_element(self) -> Option<Self>;
    fn next_sibling_element(self) -> Option<Self>;
    fn prev_sibling_element(self) -> Option<Self>;
    fn first_child_element(self) -> Option<Self>;
    fn state(self, _name: &str) -> bool {
        false
    }
}
impl Subject for roxmltree::Node<'_, '_> {
    fn tag(&self) -> &str {
        self.tag_name().name()
    }
    fn attr(&self, name: &str) -> Option<&str> {
        self.attribute(name)
    }
    fn empty(self) -> bool {
        !self.has_children()
    }
    fn parent_element(self) -> Option<Self> {
        roxmltree::Node::parent_element(&self)
    }
    fn next_sibling_element(self) -> Option<Self> {
        roxmltree::Node::next_sibling_element(&self)
    }
    fn prev_sibling_element(self) -> Option<Self> {
        roxmltree::Node::prev_sibling_element(&self)
    }
    fn first_child_element(self) -> Option<Self> {
        self.first_element_child()
    }
}
fn siblings<N: Subject>(node: N, reverse: bool) -> impl Iterator<Item = N> {
    std::iter::successors(Some(node), move |n| {
        if reverse {
            n.next_sibling_element()
        } else {
            n.prev_sibling_element()
        }
    })
}

#[derive(Clone, Debug)]
pub struct Part {
    pub location: (u32, u32),
    pub raw: String,
    pub children: Vec<Part>,
}

fn read<'i>(p: &mut Parser<'i>, depth: usize) -> Result<Vec<Part>, ParseError<String>> {
    if depth > 64 {
        return Err(ParseError::custom("CSS nesting too deep".to_owned()));
    }
    let mut parts = vec![];
    loop {
        let start = p.position();
        let pos = p.current_source_location();
        let Ok(t) = p.next_including_whitespace_and_comments().cloned() else {
            break;
        };
        if t.is_parse_error() {
            return Err(ParseError::custom("invalid CSS token".to_owned()));
        }
        let (children, raw) = match t {
            Token::Function(_)
            | Token::ParenthesisBlock
            | Token::CurlyBracketBlock
            | Token::SquareBracketBlock => {
                let close = match t {
                    Token::CurlyBracketBlock => '}',
                    Token::SquareBracketBlock => ']',
                    _ => ')',
                };
                let open = p.slice_from(start).to_owned();
                let nested = p.parse_nested_block(|inner| read(inner, depth + 1))?;
                if !p.slice_from(start).ends_with(close) {
                    return Err(ParseError::custom("unclosed CSS block".to_owned()));
                }
                (nested, open)
            }
            Token::Comment(_) => continue,
            Token::WhiteSpace(_) => (vec![], " ".into()),
            _ => (vec![], p.slice_from(start).to_owned()),
        };
        parts.push(Part {
            location: (pos.line + 1, pos.column),
            raw,
            children,
        });
    }
    Ok(parts)
}

pub fn tokens(input: &str) -> Result<Vec<Part>, String> {
    let mut parser = Parser::new(input);
    read(&mut parser, 0).map_err(|e| {
        let pos = parser.current_source_location();
        format!(
            "CSS line {} column {}: {:?}",
            pos.line + 1,
            pos.column,
            e.kind
        )
    })
}
impl Part {
    pub fn close(&self) -> &'static str {
        match self.raw.as_str() {
            "{" => "}",
            "[" => "]",
            s if s.ends_with('(') => ")",
            _ => "",
        }
    }
}
pub fn serialize(parts: &[Part]) -> String {
    let mut out = String::new();
    for p in parts {
        out.push_str(&p.raw);
        if !p.close().is_empty() {
            out.push_str(&serialize(&p.children));
            out.push_str(p.close())
        }
    }
    out
}
pub fn trim(mut parts: &[Part]) -> &[Part] {
    while parts.first().is_some_and(|p| p.raw == " ") {
        parts = &parts[1..];
    }
    while parts.last().is_some_and(|p| p.raw == " ") {
        parts = &parts[..parts.len() - 1];
    }
    parts
}

#[derive(Clone)]
pub struct Decl {
    pub location: (u32, u32),
    pub name: String,
    pub value: Vec<Part>,
    pub important: bool,
}
pub fn declarations(body: &[Part]) -> Result<Vec<Decl>, String> {
    let mut out = vec![];
    for parts in body.split(|p| p.raw == ";") {
        let parts = trim(parts);
        if parts.is_empty() {
            continue;
        }
        let Some(i) = parts.iter().position(|p| p.raw == ":") else {
            return Err(format!("missing colon in {}", serialize(parts)));
        };
        let [name] = trim(&parts[..i]) else {
            return Err("expected property".into());
        };
        let mut value = trim(&parts[i + 1..]);
        let mut important = false;
        if value
            .last()
            .is_some_and(|p| p.raw.eq_ignore_ascii_case("important"))
        {
            let rest = trim(&value[..value.len() - 1]);
            if rest.last().is_some_and(|p| p.raw == "!") {
                important = true;
                value = trim(&rest[..rest.len() - 1]);
            }
        }
        if value.is_empty() {
            return Err(format!("empty value for {}", name.raw));
        }
        out.push(Decl {
            location: name.location,
            name: if name.raw.starts_with("--") {
                name.raw.clone()
            } else {
                name.raw.to_ascii_lowercase()
            },
            value: value.to_vec(),
            important,
        })
    }
    Ok(out)
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum State {
    #[default]
    Base,
    Hover,
    Active,
    Checked,
    Focus,
}

enum Atom {
    Simple(Part),
    Logical {
        negate: bool,
        list: Vec<Selector>,
    },
    Has(Vec<(char, Selector)>),
    Nth {
        a: i32,
        b: i32,
        reverse: bool,
        typed: bool,
        filter: Vec<Selector>,
    },
}
impl Atom {
    fn test(&self, n: impl Subject) -> bool {
        match self {
            Self::Simple(p) => atom(p, n),
            Self::Logical { negate, list } => list.iter().any(|s| s.matches(n)) != *negate,
            Self::Has(conditions) => conditions
                .iter()
                .any(|(relation, inner)| inner.forward(n, *relation, 0)),
            Self::Nth {
                a,
                b,
                typed,
                reverse,
                filter,
            } => {
                let included = |candidate| {
                    filter.is_empty() || filter.iter().any(|sel| sel.matches(candidate))
                };
                if !included(n) {
                    return false;
                }
                let i = 1 + siblings(n, *reverse)
                    .skip(1)
                    .filter(|c| (!*typed || c.tag() == n.tag()) && included(*c))
                    .count();
                let delta = i as i64 - i64::from(*b);
                let a = i64::from(*a);
                if a == 0 {
                    delta == 0
                } else {
                    delta % a == 0 && delta / a >= 0
                }
            }
        }
    }
}

pub struct Selector {
    compounds: Vec<Vec<Atom>>,
    joins: Vec<char>,
    pub state: State,
    pub live: bool,
    pub nonlocal: bool,
    pub specificity: [u16; 3],
}
impl Selector {
    /// A local mutation can affect this node alone when no atom follows
    /// relationships to other nodes. Keep logical and filtered cases conservative.
    pub fn simple_subject(&self) -> bool {
        self.joins.is_empty()
            && self
                .compounds
                .iter()
                .flatten()
                .all(|a| matches!(a, Atom::Simple(_)))
    }
    /// This form of :has can only change on ancestors of a changed node.
    pub fn ancestor_subject(&self) -> bool {
        self.joins.is_empty()
            && self.compounds.iter().flatten().all(|atom| match atom {
                Atom::Simple(_) => true,
                Atom::Has(list) => list
                    .iter()
                    .all(|(join, s)| matches!(join, ' ' | '>') && s.simple_subject()),
                _ => false,
            })
    }
    /// Sibling combinators with simple compounds stay in the parent's subtree.
    pub fn sibling_subject(&self) -> bool {
        self.joins.iter().all(|c| matches!(c, '+' | '~'))
            && self
                .compounds
                .iter()
                .flatten()
                .all(|a| matches!(a, Atom::Simple(_)))
    }
    pub fn parse(parts: &[Part]) -> Result<Self, String> {
        let mut s = Self {
            compounds: vec![],
            joins: vec![],
            state: State::Base,
            live: false,
            nonlocal: false,
            specificity: [0; 3],
        };
        let mut left = trim(parts);
        while !left.is_empty() {
            let n = left
                .iter()
                .position(|p| matches!(p.raw.as_str(), " " | ">" | "+" | "~"))
                .unwrap_or(left.len());
            if n == 0 {
                return Err("empty selector".into());
            }
            let mut atoms = vec![];
            let mut it = left[..n].iter();
            while let Some(p) = it.next() {
                match p.raw.as_str() {
                    "." => {
                        s.specificity[1] += 1;
                        let mut class = it.next().ok_or("missing class")?.clone();
                        class.raw.insert(0, '.');
                        atoms.push(Atom::Simple(class));
                    }
                    ":" => {
                        let ps = it.next().ok_or("missing pseudo-class")?;
                        let name = ps.raw.as_str();
                        if matches!(name, "is(" | "where(" | "not(" | "has(") {
                            let mut selectors = vec![];
                            let mut specificity = [0; 3];
                            for arg in ps.children.split(|p| p.raw == ",") {
                                let mut parts = trim(arg);
                                let mut relation = ' ';
                                if name == "has("
                                    && let Some(first) = parts.first()
                                    && matches!(first.raw.as_str(), ">" | "+" | "~")
                                {
                                    relation = first.raw.chars().next().unwrap();
                                    parts = trim(&parts[1..]);
                                }
                                let sel = Self::parse(parts)?;
                                s.live |= sel.live;
                                s.nonlocal |= sel.nonlocal || name == "has(";
                                specificity = specificity.max(sel.specificity);
                                selectors.push((relation, sel));
                            }
                            if name != "where(" {
                                for (dest, source) in s.specificity.iter_mut().zip(specificity) {
                                    *dest = dest.saturating_add(source)
                                }
                            }
                            atoms.push(if name == "has(" {
                                Atom::Has(selectors)
                            } else {
                                Atom::Logical {
                                    negate: name == "not(",
                                    list: selectors.into_iter().map(|(_, s)| s).collect(),
                                }
                            });
                            continue;
                        }
                        s.specificity[1] += 1;
                        if matches!(
                            name,
                            "nth-child("
                                | "nth-last-child("
                                | "nth-of-type("
                                | "nth-last-of-type("
                                | "first-of-type"
                                | "last-of-type"
                        ) {
                            let mut filter = Vec::new();
                            let (a, b) = if name.ends_with('(') {
                                let mut formula = ps.children.as_slice();
                                if !name.contains("of-type")
                                    && let Some(i) = formula
                                        .iter()
                                        .position(|p| p.raw.eq_ignore_ascii_case("of"))
                                {
                                    let mut highest = [0; 3];
                                    for parts in formula[i + 1..].split(|p| p.raw == ",") {
                                        let sel = Self::parse(parts)?;
                                        highest = highest.max(sel.specificity);
                                        s.live |= sel.live;
                                        filter.push(sel);
                                    }
                                    // A changed sibling can shift every filtered position.
                                    s.nonlocal = true;
                                    for (dest, add) in s.specificity.iter_mut().zip(highest) {
                                        *dest = dest.saturating_add(add);
                                    }
                                    formula = trim(&formula[..i]);
                                }
                                let arg = serialize(formula);
                                let mut input = Parser::new(&arg);
                                let pair = cssparser::parse_nth(&mut input)
                                    .map_err(|_| format!("invalid nth expression {arg}"))?;
                                input
                                    .expect_exhausted()
                                    .map_err(|_| format!("invalid nth expression {arg}"))?;
                                pair
                            } else {
                                (0, 1)
                            };
                            atoms.push(Atom::Nth {
                                a,
                                b,
                                typed: name.contains("of-type"),
                                filter,
                                reverse: name.contains("last"),
                            });
                            continue;
                        }
                        match name {
                            "hover" | "active" | "checked" | "focus" | "focus-visible"
                            | "focus-within" => s.live = true,
                            "root" | "first-child" | "last-child" | "only-child"
                            | "only-of-type" | "disabled" | "enabled" | "empty" => (),
                            other => return Err(format!("unsupported pseudo-class {other}")),
                        }
                        let mut pseudo = ps.clone();
                        pseudo.raw.insert(0, ':');
                        atoms.push(Atom::Simple(pseudo));
                    }
                    _ => {
                        match p.raw.as_str() {
                            "*" => (),
                            "[" => s.specificity[1] += 1,
                            name if name.starts_with('#') => s.specificity[0] += 1,
                            _ => s.specificity[2] += 1,
                        }
                        atoms.push(Atom::Simple(p.clone()))
                    }
                }
            }
            s.compounds.push(atoms);
            left = trim(&left[n..]);
            if let Some(op) = left.first() {
                if matches!(op.raw.as_str(), ">" | "+" | "~") {
                    s.nonlocal |= op.raw != ">";
                    s.joins.push(op.raw.chars().next().unwrap());
                    left = trim(&left[1..]);
                    if left.is_empty() {
                        return Err("incomplete selector".into());
                    }
                } else {
                    s.joins.push(' ')
                }
            }
        }
        if s.compounds.is_empty() || s.compounds.len() > 64 {
            return Err("invalid selector length".into());
        }
        Ok(s)
    }
    // A single visual state on the target can use the existing motion sampler.
    pub fn prepare(&mut self, props: &[Decl]) {
        if !self.live
            || !props.iter().all(|d| {
                matches!(
                    d.name.as_str(),
                    "background" | "background-color" | "transform" | "opacity" | "offset-distance"
                )
            })
        {
            return;
        }
        let Some(target) = self.compounds.last_mut() else {
            return;
        };
        let mut found = None;
        for (i, atom) in target.iter().enumerate() {
            if let Atom::Simple(p) = atom {
                let state = match p.raw.as_str() {
                    ":hover" => State::Hover,
                    ":active" => State::Active,
                    ":checked" => State::Checked,
                    ":focus" => State::Focus,
                    _ => continue,
                };
                if found.replace((i, state)).is_some() {
                    return;
                }
            }
        }
        if let Some((i, state)) = found {
            target.remove(i);
            self.state = state;
            self.live = self.compounds.iter().flatten().any(|a| match a {
                Atom::Simple(p) => matches!(
                    p.raw.as_str(),
                    ":hover"
                        | ":focus"
                        | ":checked"
                        | ":active"
                        | ":focus-within"
                        | ":focus-visible"
                ),
                Atom::Logical { list, .. } => list.iter().any(|s| s.live),
                Atom::Has(list) => list.iter().any(|(_, s)| s.live),
                Atom::Nth { filter, .. } => filter.iter().any(|s| s.live),
            });
        }
    }
    pub fn matches(&self, node: impl Subject) -> bool {
        self.test(self.compounds.len() - 1, node)
    }
    // Relative selectors in :has() start at the subject. Traversing forwards
    // keeps descendant matches scoped to it, including chained combinators.
    fn forward<N: Subject>(&self, subject: N, relation: char, i: usize) -> bool {
        let candidate = |n: N| {
            self.compounds[i].iter().all(|atom| atom.test(n))
                && (i + 1 == self.compounds.len() || self.forward(n, self.joins[i], i + 1))
        };
        match relation {
            '+' => subject.next_sibling_element().is_some_and(candidate),
            '~' => siblings(subject, true).skip(1).any(candidate),
            _ => std::iter::successors(subject.first_child_element(), |n| n.next_sibling_element())
                .any(|n| candidate(n) || (relation == ' ' && self.forward(n, ' ', i))),
        }
    }
    fn test(&self, i: usize, node: impl Subject) -> bool {
        if !self.compounds[i].iter().all(|p| p.test(node)) {
            return false;
        }
        if i == 0 {
            return true;
        }
        let previous = |n| self.test(i - 1, n);
        match self.joins[i - 1] {
            '>' => node.parent_element().is_some_and(previous),
            '+' => node.prev_sibling_element().is_some_and(previous),
            '~' => siblings(node, false).skip(1).any(previous),
            _ => std::iter::successors(node.parent_element(), |n| n.parent_element()).any(previous),
        }
    }
}
fn atom(p: &Part, n: impl Subject) -> bool {
    match p.raw.as_str() {
        "*" => true,
        ":root" => n.parent_element().is_none(),
        ":first-child" => n.prev_sibling_element().is_none(),
        ":last-child" => n.next_sibling_element().is_none(),
        ":only-child" => n.prev_sibling_element().is_none() && n.next_sibling_element().is_none(),
        ":disabled" => n.attr("disabled").is_some(),
        ":enabled" => n.attr("disabled").is_none(),
        ":empty" => n.empty(),
        ":only-of-type" => ![false, true]
            .into_iter()
            .any(|rev| siblings(n, rev).skip(1).any(|child| child.tag() == n.tag())),
        name if name.starts_with(':') => n.state(name),
        "[" => {
            let parts: Vec<_> = p
                .children
                .iter()
                .map(|t| t.raw.as_str())
                .filter(|s| *s != " ")
                .collect();
            match parts.as_slice() {
                [name] => n.attr(name).is_some(),
                [name, op, value, flags @ ..] => n.attr(name).is_some_and(|actual| {
                    let value = value.trim_matches(['\'', '"']);
                    let folded;
                    let (actual, value) = match flags {
                        [] => (actual, value),
                        [flag] if flag.eq_ignore_ascii_case("s") => (actual, value),
                        [flag] if flag.eq_ignore_ascii_case("i") => {
                            folded = (actual.to_ascii_lowercase(), value.to_ascii_lowercase());
                            (folded.0.as_str(), folded.1.as_str())
                        }
                        _ => return false,
                    };
                    if value.is_empty() && matches!(*op, "^=" | "$=" | "*=") {
                        return false;
                    }
                    match *op {
                        "=" => actual == value,
                        "|=" => {
                            actual == value
                                || actual
                                    .strip_prefix(value)
                                    .is_some_and(|suffix| suffix.starts_with('-'))
                        }
                        "~=" => actual.split_whitespace().any(|x| x == value),
                        "^=" => actual.starts_with(value),
                        "$=" => actual.ends_with(value),
                        "*=" => actual.contains(value),
                        _ => false,
                    }
                }),
                _ => false,
            }
        }
        name if name.starts_with('#') => n.attr("id") == Some(&name[1..]),
        name if name.starts_with('.') => n
            .attr("class")
            .unwrap_or("")
            .split_whitespace()
            .any(|c| c == &name[1..]),
        name => n.tag() == name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiled_selector_lists_and_relative_has() {
        let xml=roxmltree::Document::parse("<Root><Card class='sale' id='first'><Title/><Text/><Title/><Text/></Card><Card id='next'/></Root>").unwrap();
        let card = xml.root_element().first_element_child().unwrap();
        let selector = |s| Selector::parse(&tokens(s).unwrap()).unwrap();
        for s in [
            "Card:is(.sale,#next):not(#next)",
            "Card:has(> Title + Text:nth-of-type(2))",
            ":has(+ #next)",
            ":where(Card):has(Text:nth-last-child(1))",
            "Root .sale:has(Title:last-of-type)",
        ] {
            assert!(selector(s).matches(card), "{s}");
        }
        assert!(!selector("Card:has(> Card)").matches(card));
        assert!(!selector("Card:has(Title:only-of-type)").matches(card));
        assert_eq!(
            selector(":where(#first, .sale) Card").specificity,
            [0, 0, 1]
        );
        assert_eq!(selector("Card:is(.sale,#next)").specificity, [1, 0, 1]);
    }
}
