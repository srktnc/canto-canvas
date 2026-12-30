use std::collections::VecDeque;
/// Bounded snapshot history. A new edit after undo discards the redo branch.
pub struct History<T> {
    past: VecDeque<T>,
    current: T,
    future: Vec<T>,
    limit: usize,
}
impl<T> History<T> {
    pub fn new(initial: T, limit: usize) -> Self {
        Self {
            past: VecDeque::new(),
            current: initial,
            future: vec![],
            limit,
        }
    }
    pub fn current(&self) -> &T {
        &self.current
    }
    pub fn push(&mut self, next: T) -> bool
    where
        T: PartialEq,
    {
        if self.current == next {
            return false;
        }
        self.future.clear();
        self.past
            .push_back(std::mem::replace(&mut self.current, next));
        if self.past.len() > self.limit {
            self.past.pop_front();
        }
        true
    }
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.past.pop_back() else {
            return false;
        };
        self.future
            .push(std::mem::replace(&mut self.current, previous));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        self.past
            .push_back(std::mem::replace(&mut self.current, next));
        true
    }
}

#[test]
fn branching_and_eviction() {
    let mut h = History::new(1, 1);
    assert!(!h.push(1));
    assert!(h.push(2) && h.push(3) && h.undo());
    assert_eq!(*h.current(), 2);
    assert!(!h.undo());
    assert!(h.push(4));
    assert!(!h.redo());
}
