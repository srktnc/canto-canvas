//! A one-dimensional viewport. Combine two viewports for grid virtualization.
//!
//! Fixed-size rows allocate no per-row state. On first measurement the viewport
//! builds a Fenwick tree of size deltas. Updates and offset lookups are O(log n).
use std::ops::Range;
use std::time::Duration;

/// A scroll axis with variable item extents and an optional inertial target.
/// All public lengths and offsets are logical pixels.
#[derive(Debug)]
pub struct VirtualList {
    count: usize,
    estimate: f64,
    deltas: Vec<f64>,
    viewport: f64,
    offset: f64,
    target: f64,
    velocity: f64,
}

impl VirtualList {
    pub fn new(count: usize, estimated_size: f32) -> Self {
        assert!(
            estimated_size.is_finite() && estimated_size > 0.,
            "expected a positive item size"
        );
        Self {
            count,
            estimate: estimated_size as f64,
            deltas: vec![],
            viewport: 0.,
            offset: 0.,
            target: 0.,
            velocity: 0.,
        }
    }

    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn sum(&self, mut i: usize) -> f64 {
        let mut value = self.estimate * i as f64;
        if !self.deltas.is_empty() {
            while i != 0 {
                value += self.deltas[i - 1];
                i &= i - 1;
            }
        }
        value
    }

    pub fn total_size(&self) -> f64 {
        self.sum(self.count)
    }
    pub fn max_offset(&self) -> f64 {
        (self.total_size() - self.viewport).max(0.)
    }
    pub fn offset(&self) -> f64 {
        self.offset
    }
    pub fn size(&self, i: usize) -> f32 {
        assert!(i < self.count);
        (self.sum(i + 1) - self.sum(i)) as f32
    }
    /// Start of item i in viewport coordinates. Allows the trailing boundary.
    pub fn position(&self, i: usize) -> f32 {
        assert!(i <= self.count);
        (self.sum(i) - self.offset) as f32
    }

    fn index(&self, point: f64) -> usize {
        if self.deltas.is_empty() {
            return ((point / self.estimate).floor() as usize).min(self.count);
        }
        let mut base = 0;
        let mut delta = 0.;
        let mut bit = self.count.next_power_of_two();
        while bit != 0 {
            let i = base + bit;
            if i <= self.count {
                let candidate = delta + self.deltas[i - 1];
                if self.estimate * i as f64 + candidate <= point {
                    base = i;
                    delta = candidate;
                }
            }
            bit >>= 1;
        }
        base
    }
    /// Hit test a coordinate relative to the visible region.
    pub fn item_at(&self, position: f32) -> Option<usize> {
        if !(0.0..self.viewport).contains(&(position as f64)) {
            return None;
        }
        let i = self.index(self.offset + position as f64);
        (i < self.count).then_some(i)
    }

    /// Items touching the viewport plus at most `overscan` neighbors on each side.
    pub fn visible(&self, overscan: usize) -> Range<usize> {
        if self.viewport == 0. || self.is_empty() {
            return 0..0;
        }
        let start = self.index(self.offset);
        let end_point = self.offset + self.viewport;
        let mut end = self.index(end_point);
        if end < self.count && self.sum(end) < end_point {
            end += 1
        }
        start.saturating_sub(overscan)..end.saturating_add(overscan).min(self.count)
    }

    /// Appending more data preserves measured rows and screen position.
    pub fn resize(&mut self, count: usize) {
        if !self.deltas.is_empty() {
            self.deltas.truncate(count);
            for i in self.count + 1..=count {
                let start = i & (i - 1);
                let known = self.deltas.len();
                let change =
                    self.sum(known) - self.sum(start) - (known - start) as f64 * self.estimate;
                self.deltas.push(change);
            }
        }
        self.count = count;
        self.clamp();
    }

    pub fn set_viewport(&mut self, pixels: f32) {
        self.viewport = pixels.max(0.) as f64;
        self.clamp();
    }
    /// Change a row's extent without shifting the first visible item's origin.
    pub fn measure(&mut self, i: usize, size: f32) {
        assert!(i < self.count && size.is_finite() && size > 0.);
        let delta = size as f64 - (self.sum(i + 1) - self.sum(i));
        if delta.abs() < 1e-6 {
            return;
        }
        let anchor = self.index(self.offset);
        if self.deltas.is_empty() {
            self.deltas.resize(self.count, 0.)
        }
        let mut k = i;
        while k < self.count {
            self.deltas[k] += delta;
            k |= k + 1;
        }
        if i < anchor {
            self.offset += delta;
            self.target += delta;
        }
        self.clamp();
    }
    fn clamp(&mut self) {
        let limit = self.max_offset();
        self.target = self.target.clamp(0., limit);
        self.offset = self.offset.clamp(0., limit);
    }

    pub fn jump_to(&mut self, pixels: f64) {
        self.velocity = 0.;
        self.offset = if pixels.is_finite() {
            pixels.clamp(0., self.max_offset())
        } else {
            0.
        };
        self.target = self.offset;
    }
    pub fn reveal(&mut self, i: usize) {
        if i >= self.count {
            return;
        }
        let start = self.sum(i);
        let stop = self.sum(i + 1);
        let wanted = if start < self.offset {
            start
        } else {
            self.offset.max((stop - self.viewport).min(start))
        };
        self.jump_to(wanted)
    }
    /// Queue a smooth scroll. Returns false at a boundary so the host can
    /// bubble the delta to an enclosing scroll view.
    pub fn scroll(&mut self, pixels: f32) -> bool {
        if !pixels.is_finite() {
            return false;
        }
        let prev = self.target;
        self.target = (prev + pixels as f64).clamp(0., self.max_offset());
        self.target != prev
    }
    /// Initial velocity in pixels per second, e.g. at the end of a drag.
    pub fn fling(&mut self, pixels_per_second: f32) {
        if pixels_per_second.is_finite() {
            self.velocity = pixels_per_second as f64
        }
    }
    pub fn is_moving(&self) -> bool {
        self.target != self.offset || self.velocity != 0.
    }
    pub fn advance(&mut self, elapsed: Duration) {
        if !self.is_moving() {
            return;
        }
        let t = elapsed.as_secs_f64();
        let decay = (-6. * t).exp();
        let next = self.target + self.velocity * (1. - decay) / 6.;
        self.target = next.clamp(0., self.max_offset());
        self.velocity *= decay;
        if self.velocity.abs() < 1. || next != self.target {
            self.velocity = 0.;
        }
        self.offset += (self.target - self.offset) * (1. - (-24. * t).exp());
        if (self.offset - self.target).abs() < 0.05 {
            self.offset = self.target
        }
    }
    /// Thumb origin and length in track coordinates.
    pub fn thumb(&self, track: f32, min_size: f32) -> (f32, f32) {
        let track = track.max(0.);
        if self.max_offset() == 0. {
            return (0., track);
        }
        let len = (track * (self.viewport / self.total_size()) as f32)
            .clamp(min_size.clamp(0., track), track);
        (
            (self.offset / self.max_offset()) as f32 * (track - len),
            len,
        )
    }
    pub fn drag_thumb(&mut self, position: f32, track: f32, min_size: f32) {
        let (_, len) = self.thumb(track, min_size);
        if track > len {
            self.jump_to((position / (track - len)) as f64 * self.max_offset())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constant_extents_and_exact_edges() {
        let mut list = VirtualList::new(100_000, 20.);
        list.set_viewport(100.);
        assert_eq!(list.visible(2), 0..7);
        list.jump_to(1_200_000.);
        assert_eq!(list.visible(0), 60_000..60_005);
        assert_eq!(list.item_at(20.), Some(60_001));
        assert!(list.deltas.is_empty());
        list.reveal(99_999);
        assert_eq!(list.visible(3), 99_992..100_000);
        list.drag_thumb(0., 100., 12.);
        assert_eq!(list.offset(), 0.);
        assert_eq!(list.thumb(100., 12.), (0., 12.));
    }
    #[test]
    fn variable_sizes_stay_anchored_and_survive_append() {
        let mut list = VirtualList::new(17, 25.);
        list.set_viewport(100.);
        list.jump_to(201.);
        list.measure(2, 80.);
        assert_eq!(list.position(8), -1.);
        list.measure(8, 65.);
        assert_eq!(list.visible(0), 8..11);
        list.resize(65);
        assert_eq!(list.total_size(), 65. * 25. + 95.);
        for i in 0..65 {
            assert_eq!(
                list.size(i),
                match i {
                    2 => 80.,
                    8 => 65.,
                    _ => 25.,
                }
            );
        }
        list.resize(0);
        assert_eq!(list.visible(2), 0..0);
        assert_eq!(list.item_at(1.), None);
    }
    #[test]
    fn eased_scroll_terminates_and_bubbles_at_edges() {
        let mut list = VirtualList::new(300, 20.);
        list.set_viewport(120.);
        assert!(!list.scroll(-20.));
        list.fling(1000.);
        list.advance(Duration::from_millis(200));
        assert!(list.offset() > 0.);
        list.advance(Duration::from_secs(3));
        assert!(!list.is_moving());
        list.jump_to(list.max_offset());
        assert!(!list.scroll(100.));
    }
}
