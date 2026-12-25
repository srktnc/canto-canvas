//! Tokenize once. Delimiters inside functions, strings and attribute selectors
//! never split a declaration or a selector list.
use cssparser::{ParseError, Parser, Token};
use roxmltree::Node;

#[derive(Clone, Debug)]
pub struct Part {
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
        let Ok(t) = p.next_including_whitespace().cloned() else {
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
            Token::WhiteSpace(_) => (vec![], " ".into()),
            _ => (vec![], p.slice_from(start).to_owned()),
        };
        parts.push(Part { raw, children });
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
            name: name.raw.clone(),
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
    },
}
impl Atom {
    fn test(&self, n: Node<'_, '_>) -> bool {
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
            } => {
                let index = |child: &Node<'_, '_>| {
                    child.is_element() && (!*typed || child.tag_name() == n.tag_name())
                };
                let i = if *reverse {
                    n.next_siblings().filter(index).count()
                } else {
                    n.prev_siblings().filter(index).count()
                };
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
    pub specificity: [u16; 3],
}
impl Selector {
    pub fn parse(parts: &[Part]) -> Result<Self, String> {
        let mut s = Self {
            compounds: vec![],
            joins: vec![],
            state: State::Base,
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
                                if sel.state != State::Base {
                                    return Err("stateful pseudo-classes in selector functions are unsupported".into());
                                }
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
                            let (a, b) = if name.ends_with('(') {
                                let arg = serialize(&ps.children);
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
                                reverse: name.contains("last"),
                            });
                            continue;
                        }
                        let state = match ps.raw.as_str() {
                            "hover" => State::Hover,
                            "active" => State::Active,
                            "checked" => State::Checked,
                            "focus" => State::Focus,
                            "root" | "first-child" | "last-child" | "only-child"
                            | "only-of-type" | "disabled" | "enabled" | "empty" => {
                                let mut pseudo = ps.clone();
                                pseudo.raw.insert(0, ':');
                                atoms.push(Atom::Simple(pseudo));
                                continue;
                            }
                            other => return Err(format!("unsupported pseudo-class {other}")),
                        };
                        if n != left.len() || s.state != State::Base {
                            return Err("state must occur once on the target".into());
                        }
                        s.state = state;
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
    pub fn matches(&self, node: Node<'_, '_>) -> bool {
        self.test(self.compounds.len() - 1, node)
    }
    // Relative selectors in :has() start at the subject. Traversing forwards
    // keeps descendant matches scoped to it, including chained combinators.
    fn forward(&self, subject: Node<'_, '_>, relation: char, i: usize) -> bool {
        let candidate = |n: Node<'_, '_>| {
            self.compounds[i].iter().all(|atom| atom.test(n))
                && (i + 1 == self.compounds.len() || self.forward(n, self.joins[i], i + 1))
        };
        match relation {
            '>' => subject.children().filter(Node::is_element).any(candidate),
            '+' => subject.next_sibling_element().is_some_and(candidate),
            '~' => subject
                .next_siblings()
                .skip(1)
                .filter(Node::is_element)
                .any(candidate),
            _ => subject
                .descendants()
                .skip(1)
                .filter(Node::is_element)
                .any(candidate),
        }
    }
    fn test(&self, i: usize, node: Node<'_, '_>) -> bool {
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
            '~' => node
                .prev_siblings()
                .skip(1)
                .filter(Node::is_element)
                .any(previous),
            _ => node
                .ancestors()
                .skip(1)
                .filter(Node::is_element)
                .any(previous),
        }
    }
}
fn atom(p: &Part, n: Node<'_, '_>) -> bool {
    match p.raw.as_str() {
        "*" => true,
        ":root" => n.parent_element().is_none(),
        ":first-child" => n.prev_sibling_element().is_none(),
        ":last-child" => n.next_sibling_element().is_none(),
        ":only-child" => n.prev_sibling_element().is_none() && n.next_sibling_element().is_none(),
        ":disabled" => n.has_attribute("disabled"),
        ":enabled" => !n.has_attribute("disabled"),
        ":empty" => !n.has_children(),
        ":only-of-type" => n.parent().is_some_and(|p| {
            p.children()
                .filter(|child| child.is_element() && child.tag_name() == n.tag_name())
                .count()
                == 1
        }),
        "[" => {
            let parts: Vec<_> = p
                .children
                .iter()
                .map(|t| t.raw.as_str())
                .filter(|s| *s != " ")
                .collect();
            match parts.as_slice() {
                [name] => n.has_attribute(*name),
                [name, op, value] => n.attribute(*name).is_some_and(|actual| {
                    let value = value.trim_matches(['\'', '"']);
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
        name if name.starts_with('#') => n.attribute("id") == Some(&name[1..]),
        name if name.starts_with('.') => n
            .attribute("class")
            .unwrap_or("")
            .split_whitespace()
            .any(|c| c == &name[1..]),
        name => n.tag_name().name() == name,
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
