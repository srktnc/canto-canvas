fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}
#[derive(Clone, Copy)]
pub enum Control {
    Primary,
    Secondary,
    Outline,
    Destructive,
    Ghost,
    CheckBox(bool),
    Switch(bool),
    Input,
    Slider,
}
impl Control {
    /// Application owns the state. Input labels a native Canvas slot for the
    /// editor and the other interactive controls dispatch actions by ID.
    pub fn view(self, id: &str, label: &str) -> String {
        let id = escape(id);
        let label = escape(label);
        let class = match self {
            Self::Primary => "primary",
            Self::Secondary => "secondary",
            Self::Outline => "outline",
            Self::Destructive => "destructive",
            Self::Ghost => "ghost",
            Self::CheckBox(value) | Self::Switch(value) => {
                let role = if matches!(self, Self::Switch(_)) {
                    "switch"
                } else {
                    "checkbox"
                };
                let mark = if value { "✓" } else { "○" };
                return format!(
                    r#"<Button id="{id}" role="{role}" checked="{value}" aria-label="{label}" class="btn toggle">{mark}  {label}</Button>"#
                );
            }
            Self::Input => {
                return format!(r#"<Canvas id="{id}" aria-label="{label}" class="field-slot"/>"#);
            }
            Self::Slider => {
                return format!(r#"<Slider id="{id}" aria-label="{label}" class="range"/>"#);
            }
        };
        format!(r#"<Button id="{id}" class="btn {class}">{label}</Button>"#)
    }
}
#[test]
fn labels_are_text() {
    let view = Control::Primary.view("save", "a & <b>");
    assert!(view.contains("a &amp; &lt;b&gt;"));
}

#[derive(Clone, Copy)]
pub enum Overlay {
    Dialog,
    Popover,
    Tooltip,
    Sheet,
}
impl Overlay {
    /// Mount within a positioned parent. Focus and dismissal use Disclosure.
    pub fn view(self, id: &str, title: &str, body: &str) -> String {
        let (class, role) = match self {
            Self::Dialog => ("dialog", "dialog"),
            Self::Popover => ("popover", "group"),
            Self::Tooltip => ("tooltip", "status"),
            Self::Sheet => ("sheet", "dialog"),
        };
        let id = escape(id);
        let title = escape(title);
        let body = escape(body);
        let close = if matches!(self, Self::Tooltip) {
            String::new()
        } else {
            Control::Outline.view(&format!("{}-close", id.as_str()), "Close")
        };
        format!(
            r#"<Box class="floating {class}" id="{id}" role="{role}" aria-label="{title}"><Text class="floating-title">{title}</Text><Text>{body}</Text>{close}</Box>"#
        )
    }
}

/// Filtering keeps the original option indices for command dispatch.
pub fn options(id: &str, labels: &[&str], query: &str, selected: Option<usize>) -> String {
    use std::fmt::Write;
    let query = query.trim().to_lowercase();
    let id = escape(id);
    let mut out = format!(r#"<Box class="menu" id="{id}" role="menu">"#);
    for (i, label) in labels
        .iter()
        .enumerate()
        .filter(|(_, v)| v.to_lowercase().contains(&query))
    {
        let text = escape(label);
        let mark = if Some(i) == selected { "✓ " } else { "" };
        write!(
            out,
            r#"<Button role="menuitem" class="menu-item" id="{id}-{i}">{mark}{text}</Button>"#
        )
        .unwrap();
    }
    out.push_str("</Box>");
    out
}
#[test]
fn search_preserves_ids() {
    let view = options("cmd", &["Open", "Save"], "av", Some(1));
    assert!(view.contains("cmd-1") && !view.contains("cmd-0"));
}

/// Gregorian date picker with a Monday-first calendar and stable day IDs.
pub fn calendar(id: &str, year: u16, month: u8, selected: Option<u8>) -> Result<String, String> {
    use std::fmt::Write;
    if year == 0 || !(1..=12).contains(&month) {
        return Err("invalid month or year".into());
    }
    let y = u32::from(year);
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let m = usize::from(month - 1);
    if selected.is_some_and(|d| d == 0 || d > days[m]) {
        return Err("invalid day".into());
    }
    let past = y - 1;
    let offset = (past * 365 + past / 4 - past / 100
        + past / 400
        + days[..m].iter().map(|d| u32::from(*d)).sum::<u32>())
        % 7;
    let id = escape(id);
    let mut out =
        format!(r#"<Box class="calendar" id="{id}" role="grid" aria-label="{year}-{month:02}">"#);
    for _ in 0..offset {
        out.push_str("<Box/>");
    }
    for day in 1..=days[m] {
        let class = if Some(day) == selected {
            "day primary"
        } else {
            "day ghost"
        };
        write!(out,r#"<Button class="{class}" id="{id}-{day}" aria-label="{year}-{month:02}-{day:02}">{day}</Button>"#).unwrap();
    }
    out.push_str("</Box>");
    Ok(out)
}
#[test]
fn leap_days_and_alignment() {
    assert!(calendar("a", 1900, 2, Some(29)).is_err());
    assert!(calendar("a", 2000, 2, Some(29)).is_ok());
    assert_eq!(
        calendar("a", 2024, 1, None)
            .unwrap()
            .matches("<Box/>")
            .count(),
        0
    );
}

pub fn tabs(id: &str, labels: &[&str], selected: usize) -> String {
    use std::fmt::Write;
    let id = escape(id);
    let mut out = format!(r#"<Row class="tabs" role="tablist" id="{id}">"#);
    for (i, label) in labels.iter().enumerate() {
        write!(
            out,
            r#"<Button class="tab" id="{id}-{i}" role="tab" aria-selected="{}">{}</Button>"#,
            i == selected,
            escape(label)
        )
        .unwrap();
    }
    out.push_str("</Row>");
    out
}
pub fn accordion(id: &str, label: &str, details: &str, expanded: bool) -> String {
    let id = escape(id);
    let body = if expanded {
        format!("<Text>{}</Text>", escape(details))
    } else {
        String::new()
    };
    format!(
        r#"<Box class="accordion"><Button class="btn ghost" id="{id}" aria-expanded="{expanded}">{}</Button>{body}</Box>"#,
        escape(label)
    )
}
#[derive(Clone, Copy, Default)]
pub struct Carousel {
    pub index: usize,
}
impl Carousel {
    pub fn advance(&mut self, items: usize, back: bool) -> Option<usize> {
        if items == 0 {
            self.index = 0;
            return None;
        }
        self.index %= items;
        self.index = if back {
            self.index.checked_sub(1).unwrap_or(items - 1)
        } else {
            (self.index + 1) % items
        };
        Some(self.index)
    }
    pub fn view(&self, id: &str, items: &[&str]) -> String {
        let Some(title) = items.get(self.index) else {
            return String::new();
        };
        format!(
            r#"<Row class="carousel">{}<Text class="fill">{}</Text>{}</Row>"#,
            Control::Outline.view(&format!("{id}-prev"), "‹"),
            escape(title),
            Control::Outline.view(&format!("{id}-next"), "›")
        )
    }
}
#[test]
fn carousel_wraps_and_clears() {
    let mut c = Carousel::default();
    assert_eq!(c.advance(3, true), Some(2));
    assert_eq!(c.advance(0, false), None);
    assert_eq!(c.index, 0);
}

pub fn toast(message: &str, error: bool) -> String {
    let (class, role) = if error {
        ("alert error", "alert")
    } else {
        ("alert", "status")
    };
    format!(
        r#"<Text role="{role}" class="{class}">{}</Text>"#,
        escape(message)
    )
}
pub fn progress(percent: u8) -> String {
    let percent = percent.min(100);
    format!(
        r#"<Box class="meter" role="progressbar" aria-label="{percent}%" aria-valuenow="{percent}"><Box class="meter-fill" style="width:{percent}%"/></Box>"#
    )
}
pub fn skeleton(lines: usize) -> String {
    format!(
        r#"<Box aria-hidden="true" class="skeleton">{}</Box>"#,
        "<Box class=\"placeholder\"/>".repeat(lines.min(64))
    )
}
#[test]
fn progress_has_a_finite_range() {
    assert!(progress(210).contains("width:100%"));
    assert_eq!(skeleton(100).matches("placeholder").count(), 64);
}
