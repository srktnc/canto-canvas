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
