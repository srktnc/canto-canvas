//! State transitions shared by native panels and retained markup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Disclosure {
    open: bool,
    trigger: Option<u64>,
}
impl Disclosure {
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn show(&mut self, trigger: u64) {
        if !self.open {
            self.trigger = Some(trigger);
        }
        self.open = true;
    }
    /// Returns the target to restore keyboard focus to, once per dismissal.
    pub fn dismiss(&mut self) -> Option<u64> {
        self.open = false;
        self.trigger.take()
    }
}
#[derive(Clone, Debug, Default)]
pub struct Choice {
    pub selected: Option<usize>,
    pub highlighted: Option<usize>,
}
impl Choice {
    pub fn step(
        &mut self,
        count: usize,
        backwards: bool,
        enabled: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let mut at = self.highlighted.or(self.selected).filter(|&i| i < count);
        self.highlighted = None;
        for _ in 0..count {
            let i = if backwards {
                at.map_or(count - 1, |v| v.checked_sub(1).unwrap_or(count - 1))
            } else {
                at.map_or(0, |v| (v + 1) % count)
            };
            if enabled(i) {
                self.highlighted = Some(i);
                break;
            }
            at = Some(i);
        }
        self.highlighted
    }
    pub fn accept(&mut self, count: usize, enabled: impl Fn(usize) -> bool) -> Option<usize> {
        let i = self
            .highlighted
            .take()
            .filter(|&i| i < count && enabled(i))?;
        self.selected = Some(i);
        Some(i)
    }
}
#[test]
fn disabled_options_never_activate() {
    let mut c = Choice::default();
    assert_eq!(c.step(3, false, |i| i == 1), Some(1));
    assert_eq!(c.accept(3, |_| false), None);
    assert_eq!(c.step(0, true, |_| true), None);
    let mut d = Disclosure::default();
    d.show(3);
    d.show(4);
    assert_eq!(d.dismiss(), Some(3));
    assert_eq!(d.dismiss(), None);
}
