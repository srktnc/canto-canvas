//! Optional, input-transparent layout inspector. Draw last in the UI's logical coordinates.
use crate::{
    paint::{Align, Canvas, Color, Paint, Path, Rect},
    ui::Ui,
};
use std::{collections::VecDeque, time::Duration};
use unicode_segmentation::UnicodeSegmentation;

const HISTORY: usize = 60;
const ROW: f32 = 23.;
const PAD: f32 = 18.;
const MUTED: &str = "abafc4";
const INK: &str = "f3f3ff";
const ACCENT: &str = "ccb5ff";
const MINT: &str = "78edc6";

/// One frame of CPU and renderer counters. Layout counters describe the last
/// layout that actually ran and are unchanged when that result is reused.
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct FrameSample {
    pub cpu_ms: f32,
    /// Last uncached layout observed since the previous draw. None on reuse.
    pub layout_reason: Option<&'static str>,
    /// Paint activity observed in this sample (multiple paths can coexist).
    pub paint_activity: &'static str,
    /// Optional CPU wall time through completion of submitted GPU work.
    pub fenced_ms: Option<f32>,
    pub draws: usize,
    pub instances: usize,
    pub reused: usize,
    pub uploads: usize,
    pub transforms: usize,
    pub sampled: usize,
    pub instance_buffer_bytes: u64,
    pub host_instance_bytes: u64,
    pub upload_bytes: u64,
    /// Wall time blocked on a completion fence, including scheduling.
    pub wait_ms: Option<f32>,
    /// Only present when the host provided a valid GPU timestamp pair.
    pub gpu_pass_ms: Option<f32>,
    pub last_styles_resolved: usize,
    pub last_layout_passes: usize,
    pub last_leaves_measured: usize,
}
#[derive(Default)]
pub struct Inspector {
    visible: bool,
    times: VecDeque<f32>,
    frames: VecDeque<FrameSample>,
    events: VecDeque<&'static str>,
    performance: bool,
    layout_stamp: Option<u64>,
}

fn panel(view: Rect, cursor_x: f32, rows: usize) -> Rect {
    let w = (view.w * 0.5 - 2. * PAD).clamp(0., 356.);
    let x = if cursor_x < view.center().0 {
        view.x + view.w - w - PAD
    } else {
        view.x + PAD
    };
    Rect::new(
        x,
        view.y + PAD,
        w,
        (332. + ROW * rows as f32).min(view.h - 2. * PAD),
    )
}

fn label(c: &mut Canvas, r: Rect, text: &str, ink: &str, size: f32, align: Align) {
    let paint = c.font(
        Color::hex(ink),
        size,
        if size >= 15. { 650. } else { 500. },
        false,
    );
    let width = |s: &str| {
        c.vg.measure_text(0., 0., s, &paint)
            .map_or(0., |m| m.width())
    };
    if width(text) <= r.w {
        c.text(r, text, paint, align);
        return;
    }
    let available = r.w - width("…");
    let starts = text
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let n = starts.partition_point(|i| width(&text[..*i]) <= available);
    let end = if n == 0 { 0 } else { starts[n - 1] };
    c.text(r, &format!("{}…", &text[..end]), paint, align);
}

fn outlines(c: &mut Canvas, ui: &Ui, picked: Option<usize>) {
    let mut layout = Path::new();
    let mut selection = Path::new();
    for (index, el) in ui.elements().iter().enumerate() {
        let r = el.bounds;
        if r.w <= 0. || r.h <= 0. {
            continue;
        }
        let path = if Some(index) == picked {
            &mut selection
        } else {
            &mut layout
        };
        let corner = |x, y| ui.world(index).transform_point(x, y);
        let (x, y) = corner(r.x, r.y);
        path.move_to(x, y);
        for (x, y) in [(r.x + r.w, r.y), (r.x + r.w, r.y + r.h), (r.x, r.y + r.h)] {
            let (x, y) = corner(x, y);
            path.line_to(x, y);
        }
        path.close();
    }
    c.vg.stroke_path(&layout, &Paint::color(Color::hex("b29aff4d")));
    if picked.is_some() {
        c.vg.fill_path(&selection, &Paint::color(Color::hex("78edc618")));
        let mut edge = Paint::color(Color::hex(MINT));
        edge.set_line_width(1.8);
        c.vg.stroke_path(&selection, &edge);
    }
}

/// Map a board inside a larger window to UI coordinates without scaling the inspector itself.
#[derive(Clone, Copy)]
pub struct BoardSpace {
    pub origin: (f32, f32),
    pub scale: f32,
    pub clip: Rect,
}
impl Inspector {
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
        self.times.clear();
        self.frames.clear();
        self.events.clear();
        self.layout_stamp = None;
    }
    fn layout_reason(&mut self, ui: &Ui) -> Option<&'static str> {
        let (stamp, reason) = ui.layout_stamp;
        (self.layout_stamp.replace(stamp) != Some(stamp)).then_some(reason)
    }
    pub fn profiling(&self) -> bool {
        self.visible && self.performance
    }
    /// Attach a measured draw-to-fence duration to the most recent sample.
    pub fn finish_frame(&mut self, elapsed: Duration) {
        if self.profiling()
            && let Some(last) = self.frames.back_mut()
        {
            last.fenced_ms = Some(elapsed.as_secs_f32() * 1000.);
        }
    }
    /// Attach the wait portion of a synchronized frame separately from CPU recording.
    pub fn finish_wait(&mut self, elapsed: Duration, wait: Duration) {
        self.finish_frame(elapsed);
        if self.profiling()
            && let Some(frame) = self.frames.back_mut()
            && wait <= elapsed
        {
            frame.wait_ms = Some(wait.as_secs_f32() * 1000.);
        }
    }
    /// Attach timestamps from the most recent frame before starting another one.
    /// Pass the device queue timestamp period in nanoseconds per tick.
    pub fn gpu_pass(&mut self, start: u64, end: u64, period_ns: f32) -> bool {
        let ms = end.saturating_sub(start) as f64 * period_ns as f64 * 1e-6;
        if self.profiling()
            && (ms as f32).is_finite()
            && ms > 0.
            && let Some(frame) = self.frames.back_mut()
        {
            frame.gpu_pass_ms = Some(ms as f32);
            return true;
        }
        false
    }
    pub fn toggle_performance(&mut self) {
        if !self.visible {
            self.toggle();
            self.performance = true;
        } else {
            self.performance = !self.performance;
        }
    }
    /// Record an event kind without storing text input or pointer coordinates.
    pub fn event(&mut self, kind: &'static str) {
        if self.visible {
            if self.events.len() == HISTORY {
                self.events.pop_front();
            }
            self.events.push_back(kind);
        }
    }
    /// Export a directed reader graph without logging application values.
    pub fn dependency_graph<T>(root: &crate::reactive::Signal<T>) -> serde_json::Value {
        let nodes=root.dependencies().iter().enumerate().map(|(id,node)|{
            serde_json::json!({"id":id,"kind":node.kind,"dirty":node.dirty,"runs":node.runs,"readers":node.readers})
        }).collect::<Vec<_>>();
        serde_json::json!({"root":0,"nodes":nodes})
    }
    pub fn frames(&self) -> impl ExactSizeIterator<Item = &FrameSample> {
        self.frames.iter()
    }
    /// Nearest-rank p50 and p95 over at most 60 frames. No heap allocation.
    pub fn cpu_percentiles(&self) -> Option<[f32; 2]> {
        let n = self.times.len();
        if n == 0 {
            return None;
        }
        let mut data = [0.; HISTORY];
        for (out, value) in data.iter_mut().zip(&self.times) {
            *out = *value;
        }
        data[..n].sort_unstable_by(f32::total_cmp);
        Some([data[n.div_ceil(2) - 1], data[(95 * n).div_ceil(100) - 1]])
    }
    /// The CPU duration excludes the inspector, GPU execution and presentation.
    pub fn trace(&self) -> serde_json::Value {
        serde_json::json!({"version":1,"frames":self.frames,"cpu_p50_p95_ms":self.cpu_percentiles(),"recent_events":self.events})
    }

    /// Pass CPU time spent generating this frame's draw commands before inspection.
    /// Samples exclude GPU execution, presentation and the inspector itself.
    pub fn draw(&mut self, c: &mut Canvas, view: Rect, ui: &Ui, cursor: (f32, f32), cpu: Duration) {
        self.draw_board(
            c,
            view,
            ui,
            cursor,
            cpu,
            BoardSpace {
                origin: (0., 0.),
                scale: 1.,
                clip: view,
            },
        )
    }
    pub fn draw_board(
        &mut self,
        c: &mut Canvas,
        view: Rect,
        ui: &Ui,
        cursor: (f32, f32),
        cpu: Duration,
        space: BoardSpace,
    ) {
        if !self.visible || !space.scale.is_finite() || space.scale <= 0. {
            return;
        }
        if self.times.len() == HISTORY {
            self.times.pop_front();
        }
        let ms = cpu.as_secs_f32() * 1000.;
        self.times.push_back(ms);
        let b = c.batch_stats();
        let scene = ui.scene_stats();
        if self.frames.len() == HISTORY {
            self.frames.pop_front();
        }
        let layout = ui.layout_stats();
        let layout_reason = self.layout_reason(ui);
        let paint_activity = if b.uploaded_instances > 0 {
            "upload"
        } else if scene.sampled > 0 {
            "animation"
        } else if scene.transforms > 0 {
            "transform"
        } else if b.reused > 0 {
            "retained"
        } else {
            "no box activity"
        };
        self.frames.push_back(FrameSample {
            layout_reason,
            paint_activity,
            cpu_ms: ms,
            fenced_ms: None,
            draws: b.draws,
            instances: b.instances,
            reused: b.reused,
            uploads: b.uploaded_instances,
            transforms: scene.transforms,
            sampled: scene.sampled,
            instance_buffer_bytes: c.instance_buffer_bytes(),
            host_instance_bytes: c.host_instance_bytes(),
            upload_bytes: c.instance_upload_bytes(),
            wait_ms: None,
            gpu_pass_ms: None,
            last_styles_resolved: layout.styles_resolved,
            last_layout_passes: layout.layout_passes,
            last_leaves_measured: layout.leaves_measured,
        });
        let clip = space.clip;
        let (x, y) = space.origin;
        let picked = if (clip.x..clip.x + clip.w).contains(&cursor.0)
            && (clip.y..clip.y + clip.h).contains(&cursor.1)
        {
            ui.inspect_at((cursor.0 - x) / space.scale, (cursor.1 - y) / space.scale)
        } else {
            None
        };
        c.vg.save();
        c.vg.save();
        c.vg.intersect_scissor(clip.x, clip.y, clip.w, clip.h);
        c.vg.translate(x, y);
        c.vg.scale(space.scale, space.scale);
        outlines(c, ui, picked);
        c.vg.restore();
        let mut props = picked
            .into_iter()
            .flat_map(|i| ui.computed(i))
            .collect::<Vec<_>>();
        props.sort_unstable_by_key(|(k, _)| *k);
        let metrics;
        if self.performance {
            let [p50, p95] = self.cpu_percentiles().unwrap();
            metrics = [
                (
                    "CPU p50 / p95".to_string(),
                    format!("{p50:.2} / {p95:.2} ms"),
                ),
                (
                    "Host / GPU bytes".into(),
                    format!(
                        "{} / {}",
                        c.host_instance_bytes(),
                        c.instance_buffer_bytes()
                    ),
                ),
                (
                    "Prev CPU + GPU".into(),
                    self.frames
                        .iter()
                        .rev()
                        .find_map(|f| f.fenced_ms)
                        .map_or_else(|| "—".into(), |n| format!("{n:.2} ms")),
                ),
                (
                    "Layout".into(),
                    layout_reason.map_or_else(
                        || "cached".to_owned(),
                        |reason| format!("{reason} · {} passes", layout.layout_passes),
                    ),
                ),
                ("Paint".into(), paint_activity.into()),
                ("Box draws".to_string(), b.draws.to_string()),
                (
                    "GPU pass / wait".into(),
                    self.frames.iter().rev().nth(1).map_or_else(
                        || "—".into(),
                        |f| {
                            let show = |ms: Option<f32>| {
                                ms.map_or_else(|| "—".into(), |v| format!("{v:.2}"))
                            };
                            format!("{} / {} ms", show(f.gpu_pass_ms), show(f.wait_ms))
                        },
                    ),
                ),
                ("Retained".into(), b.reused.to_string()),
                ("Upload bytes".into(), c.instance_upload_bytes().to_string()),
                ("Transforms".into(), scene.transforms.to_string()),
                ("Motion samples".into(), scene.sampled.to_string()),
                (
                    "Last input".into(),
                    self.events.back().copied().unwrap_or("—").to_owned(),
                ),
            ];
            props = metrics.iter().map(|(k, v)| (k, v)).collect();
        }
        let capacity = ((view.h - 332. - 2. * PAD) / ROW).floor() as usize;
        let rows = props.len().max(1).min(capacity).min(12);
        let card = panel(view, cursor.0, rows);
        if card.w < 210. || card.h < 50. {
            c.vg.restore();
            return;
        }
        c.rect(card, 14., &Paint::color(Color::hex("57546e")));
        c.rect(card.inset(1.), 13., &Paint::color(Color::hex("141420fc")));
        c.vg.intersect_scissor(card.x, card.y, card.w, card.h);
        let body = card.inset(PAD);
        let row = |dy| Rect::new(body.x, body.y + dy, body.w, 20.);
        let split = |c: &mut Canvas, dy| {
            c.rect(
                Rect::new(body.x, body.y + dy, body.w, 1.),
                0.,
                &Paint::color(Color::hex("353547")),
            )
        };
        let mut title = row(0.);
        title.x += 14.;
        c.dot(body.x + 4., title.center().1, 3.5, Color::hex(MINT));
        label(c, title, "CANTO   /   INSPECTOR", ACCENT, 11., Align::Left);
        label(c, row(0.), "F1", MUTED, 12., Align::Right);
        let (tag, bounds, motion) = match picked {
            Some(i) => {
                let e = &ui.elements()[i];
                let b = e.bounds;
                let tag = if e.id.is_empty() {
                    e.tag.clone()
                } else {
                    format!("{}#{}", e.tag, e.id)
                };
                (
                    tag,
                    format!(
                        "x {:.0}    y {:.0}       {:.0} × {:.0} px",
                        b.x, b.y, b.w, b.h
                    ),
                    ui.motion_info(i),
                )
            }
            None => (
                "Hover an element".into(),
                format!("{} elements", ui.elements().len()),
                "—".into(),
            ),
        };
        label(c, row(34.), &tag, INK, 19., Align::Left);
        label(c, row(61.), &bounds, MUTED, 13., Align::Left);
        split(c, 94.);
        label(
            c,
            row(106.),
            if self.performance {
                "Frame counters"
            } else {
                "Computed CSS"
            },
            INK,
            14.,
            Align::Left,
        );
        let count = if props.len() > rows {
            format!("{} of {}", rows, props.len())
        } else {
            props.len().to_string()
        };
        label(c, row(106.), &count, MUTED, 12., Align::Right);
        if props.is_empty() {
            label(c, row(133.), "No declarations", MUTED, 12., Align::Left);
        }
        for (i, (key, value)) in props.into_iter().take(rows).enumerate() {
            let mut field = row(133. + ROW * i as f32);
            let left = field.w * 0.47;
            field.w = left;
            label(c, field, key, MUTED, 12., Align::Left);
            field.x += left + 8.;
            field.w = body.w - left - 8.;
            label(c, field, value, ACCENT, 12., Align::Right);
        }
        let y = 140. + rows as f32 * ROW;
        split(c, y);
        label(c, row(y + 12.), "Motion", INK, 14., Align::Left);
        label(
            c,
            row(y + 12.),
            if ui.animating() {
                "CSS running"
            } else {
                "CSS idle"
            },
            MINT,
            12.,
            Align::Right,
        );
        label(c, row(y + 36.), &motion, MUTED, 12., Align::Left);
        split(c, y + 67.);
        label(c, row(y + 80.), "CPU draw", INK, 14., Align::Left);
        label(
            c,
            row(y + 80.),
            &format!("{ms:.2} ms"),
            MINT,
            13.,
            Align::Right,
        );
        // Fixed 16.67 ms range unless a slower frame needs more headroom.
        let peak = self.times.iter().copied().fold(1000. / 60., f32::max);
        let step = body.w / HISTORY as f32;
        let baseline = body.y + y + 138.;
        for offset in [0., 15., 30.] {
            c.rect(
                Rect::new(body.x, baseline - offset, body.w, 1.),
                0.,
                &Paint::color(Color::hex("28283a")),
            );
        }
        let mut bars = Path::new();
        for (i, dt) in self.times.iter().rev().enumerate() {
            let h = (dt / peak * 30.).max(1.);
            bars.rect(
                body.x + body.w - (i + 1) as f32 * step,
                baseline - h,
                step - 1.,
                h,
            );
        }
        c.vg.fill_path(&bars, &Paint::color(Color::hex(MINT)));
        label(
            c,
            row(y + 146.),
            &format!("History   {}/{HISTORY}", self.times.len()),
            MUTED,
            11.,
            Align::Left,
        );
        label(
            c,
            row(y + 146.),
            &format!("0–{peak:.1} ms"),
            MUTED,
            11.,
            Align::Right,
        );
        c.vg.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguish_live_layout_from_stale_counters() {
        let mut ui = Ui::parse(
            "<Window><Text id='t'>abc</Text></Window>",
            ".hot{background:red}",
        )
        .unwrap();
        let mut inspector = Inspector::default();
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(inspector.layout_reason(&ui), Some("full"));
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(inspector.layout_reason(&ui), None);
        ui.set_class("t", "hot");
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(inspector.layout_reason(&ui), Some("style"));
        ui.set_text("t", "example");
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(inspector.layout_reason(&ui), Some("text"));
        ui.try_layout(320., 200.).unwrap();
        assert_eq!(inspector.layout_reason(&ui), Some("viewport"));
    }
    #[test]
    fn trace_quantiles_use_nearest_rank_without_reordering_input() {
        let mut inspector = Inspector::default();
        assert_eq!(inspector.cpu_percentiles(), None);
        inspector.times.extend((1..=60).rev().map(|x| x as f32));
        assert_eq!(inspector.cpu_percentiles(), Some([30., 57.]));
        assert_eq!(inspector.times[0], 60.);
    }
    #[test]
    fn gpu_timing_requires_valid_device_samples() {
        let mut inspector = Inspector::default();
        inspector.toggle_performance();
        assert!(!inspector.gpu_pass(1, 2, 1.));
        inspector.frames.push_back(FrameSample::default());
        inspector.finish_wait(Duration::from_millis(3), Duration::from_millis(1));
        assert!(!inspector.gpu_pass(2, 1, 1.));
        assert!(!inspector.gpu_pass(2, 4, f32::NAN));
        assert_eq!(inspector.frames[0].gpu_pass_ms, None);
        assert!(inspector.gpu_pass(100, 500100, 2.));
        let trace = inspector.trace();
        assert_eq!(trace["frames"][0]["wait_ms"], 1.);
        assert_eq!(trace["frames"][0]["gpu_pass_ms"], 1.);
    }
    #[test]
    fn event_trace_is_bounded_and_opt_in() {
        let mut inspector = Inspector::default();
        inspector.event("key");
        assert!(inspector.events.is_empty());
        inspector.toggle_performance();
        for _ in 0..80 {
            inspector.event("move");
        }
        assert_eq!(
            inspector.trace()["recent_events"].as_array().unwrap().len(),
            HISTORY
        );
        inspector.toggle();
        assert!(inspector.events.is_empty());
    }
    #[test]
    fn overlay_avoids_the_pointer_and_preserves_screen_margins() {
        let viewport = Rect::new(0., 0., 880., 660.);
        for x in [0., 420., 440., 870.] {
            let r = panel(viewport, x, 12);
            assert!(r.x > x || r.x + r.w < x);
            assert!(
                r.x >= PAD
                    && r.y >= PAD
                    && r.x + r.w <= viewport.w - PAD
                    && r.y + r.h <= viewport.h - PAD
            );
        }
    }
}
