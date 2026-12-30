//! End-to-end wall-clock budget includes submission, device wait and scheduling.
use canto_canvas::inspector::FrameSample;
use serde::Serialize;

#[derive(Serialize)]
pub struct Budget {
    measured: usize,
    missing: usize,
    over_60hz: usize,
    over_120hz: usize,
    p95_ms: Option<f32>,
    peak_upload_bytes: u64,
}
pub fn summarize<'a>(frames: impl Iterator<Item = &'a FrameSample>) -> Budget {
    let mut times = vec![];
    let mut missing = 0;
    let mut peak_upload_bytes = 0;
    for f in frames {
        peak_upload_bytes = peak_upload_bytes.max(f.upload_bytes);
        if let Some(ms) = f.fenced_ms.filter(|v| v.is_finite() && *v >= 0.) {
            times.push(ms)
        } else {
            missing += 1;
        }
    }
    times.sort_unstable_by(f32::total_cmp);
    let measured = times.len();
    let over = |hz: f32| times.iter().filter(|&&ms| ms > 1000. / hz).count();
    Budget {
        measured,
        missing,
        over_60hz: over(60.),
        over_120hz: over(120.),
        p95_ms: if measured == 0 {
            None
        } else {
            Some(times[(measured * 95).div_ceil(100) - 1])
        },
        peak_upload_bytes,
    }
}
impl Budget {
    pub fn status(&self) -> String {
        if let Some(ms) = self.p95_ms {
            format!(
                "Fence p95 {ms:.2}ms · over 60 Hz {}/{} · over 120 Hz {}/{}",
                self.over_60hz, self.measured, self.over_120hz, self.measured
            )
        } else {
            "Enable F2 to sample frame completion".into()
        }
    }
}

#[test]
fn probe_295_frame_budget() {
    let frames: Vec<_> = (0..60)
        .map(|i| FrameSample {
            fenced_ms: (i != 0).then_some(i as f32),
            upload_bytes: i,
            ..Default::default()
        })
        .collect();
    let b = summarize(frames.iter());
    assert_eq!(
        (
            b.measured,
            b.missing,
            b.over_60hz,
            b.over_120hz,
            b.peak_upload_bytes
        ),
        (59, 1, 43, 51, 59)
    );
    assert_eq!(b.p95_ms, Some(57.));
    assert_eq!(summarize([].iter()).p95_ms, None);
    super::authoring::measure(295, "summarize_60_frames", || summarize(frames.iter()));
}

fn split_time(sample: &FrameSample) -> Option<(f32, f32)> {
    let total = sample.fenced_ms.filter(|ms| ms.is_finite() && *ms >= 0.)?;
    let wait = sample
        .wait_ms
        .filter(|ms| ms.is_finite())
        .unwrap_or(0.)
        .clamp(0., total);
    Some((total - wait, wait))
}

/// The time spent waiting is a GPU completion fence, not a hardware timestamp.
pub fn draw_timeline<'a>(
    canvas: &mut super::Canvas,
    bounds: super::Rect,
    frames: impl ExactSizeIterator<Item = &'a FrameSample>,
) {
    use super::{Align, Color, Paint, Rect};
    use canto_canvas::shadcn::DARK;
    let x = (bounds.w - 282.).max(8.);
    let y = (bounds.h - 92.).max(8.);
    canvas.rect(
        Rect::new(x, y, 266., 76.),
        9.,
        &Paint::color(Color::hex(DARK.card)),
    );
    canvas.text(
        Rect::new(x + 12., y + 2., 240., 20.),
        "Encode + wait   /   60 Hz budget",
        canvas.font(Color::hex(DARK.foreground), 12., 520., false),
        Align::Left,
    );
    let mut cursor = x + 12. + 4. * (60 - frames.len().min(60)) as f32;
    for f in frames {
        if let Some((encode, wait)) = split_time(f) {
            let a = (encode * 2.).min(44.);
            let b = (wait * 2.).min(44. - a);
            let ink = if encode + wait > 1000. / 60. {
                DARK.danger
            } else {
                DARK.success
            };
            for (offset, height, color) in [(0., a, DARK.primary), (a, b, ink)] {
                if height > 0. {
                    canvas.rect(
                        Rect::new(cursor, y + 68. - height - offset, 3., height),
                        0.,
                        &Paint::color(Color::hex(color)),
                    );
                }
            }
        }
        cursor += 4.;
    }
    canvas.rect(
        Rect::new(x + 12., y + 68. - 2000. / 60., 240., 1.),
        0.,
        &Paint::color(Color::hex(DARK.ring)),
    );
}

#[test]
fn probe_373_live_budget() {
    let mut sample = FrameSample::default();
    assert_eq!(split_time(&sample), None);
    sample.fenced_ms = Some(10.);
    sample.wait_ms = Some(3.);
    assert_eq!(split_time(&sample), Some((7., 3.)));
    let samples = [sample; 60];
    super::authoring::measure(373, "split_fenced_history", || {
        samples.map(|s| split_time(&s))
    });
}
