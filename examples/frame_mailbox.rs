//! CPU mailbox round-trip. This does not include presentation.
fn main() {
    use canto_canvas::window::LatestFrame;
    let mut w = LatestFrame::spawn(|| |i: usize| i).unwrap();
    let mut times = Vec::new();
    for frame in 0..520 {
        let start = std::time::Instant::now();
        w.replace(frame);
        w.replace(frame + 1);
        while w.poll().unwrap().is_none() {
            std::thread::yield_now();
        }
        if frame >= 20 {
            times.push(start.elapsed().as_nanos());
        }
    }
    times.sort_unstable();
    println!(
        "case,p50_ns,p95_ns\ncoalesced,{},{}",
        times[249], times[474]
    );
}
