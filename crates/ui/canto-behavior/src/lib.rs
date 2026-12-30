use canto_math::Rect;
pub fn contains(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}
/// Return the next enabled position in an ordered list of focus targets.
pub fn next_focus(len: usize, current: Option<usize>, reverse: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let current = current.filter(|i| *i < len);
    Some(if reverse {
        current.map_or(len - 1, |i| if i == 0 { len - 1 } else { i - 1 })
    } else {
        current.map_or(0, |i| (i + 1) % len)
    })
}
#[test]
fn wraps_and_handles_removed_targets() {
    assert_eq!(next_focus(0, None, true), None);
    assert_eq!(next_focus(4, Some(0), true), Some(3));
    assert_eq!(next_focus(4, Some(3), false), Some(0));
    assert_eq!(next_focus(4, Some(4), true), Some(3));
}

/// Roving focus for tabs, toolbars and menus. Skip disabled and hidden entries.
pub fn next_enabled(
    len: usize,
    current: Option<usize>,
    back: bool,
    mut enabled: impl FnMut(usize) -> bool,
) -> Option<usize> {
    let mut at = current;
    for _ in 0..len {
        let i = next_focus(len, at, back)?;
        if enabled(i) {
            return Some(i);
        }
        at = Some(i);
    }
    None
}
#[test]
fn skip_unavailable_targets() {
    assert_eq!(next_enabled(5, Some(0), true, |i| i == 2), Some(2));
    assert_eq!(next_enabled(5, None, false, |_| false), None);
}
