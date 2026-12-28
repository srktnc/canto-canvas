//! Compare the same sampled shader chain with separate and shared submissions.
use canto_canvas::{
    paint::Canvas,
    shader::{Shader, ShaderParams, viewport},
    window::Gpu,
};
use std::time::Instant;
fn main() {
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    eprintln!(
        "{} 512x256, 8 passes, 20 warmups, 120 samples",
        adapter.get_info().name
    );
    let mut c = Canvas::new(&gpu);
    let images: Vec<_> = (0..3)
        .map(|i| viewport(&gpu, &mut c, &i.to_string(), 512, 256).unwrap())
        .collect();
    let stages:Vec<_>=(0..8).map(|i|Shader::sampled(&gpu,"fn shade(uv:vec2f)->vec4f{return sample_source(uv)*0.7+vec4f(uv,frame.controls.x,1.)*0.3;}",images[0].format(),&images[if i==0{0}else{2-i%2}]).unwrap()).collect();
    let chain: Vec<_> = stages
        .iter()
        .enumerate()
        .map(|(i, s)| {
            (
                s,
                &images[1 + i % 2],
                ShaderParams {
                    controls: [i as f32 / 8., 0.],
                    ..Default::default()
                },
            )
        })
        .collect();
    let mut times = [vec![], vec![]];
    for i in 0..140 {
        for slot in [i % 2, 1 - i % 2] {
            let start = Instant::now();
            if slot == 0 {
                for &(s, t, p) in &chain {
                    s.render(&gpu, t, p).unwrap()
                }
            } else {
                Shader::render_chain(&gpu, &chain).unwrap()
            }
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            if i >= 20 {
                times[slot].push(start.elapsed())
            }
        }
    }
    for (name, mut results) in ["separate", "chain"].into_iter().zip(times) {
        results.sort_unstable();
        println!(
            "{name},{:.2},{:.2}",
            results[59].as_secs_f64() * 1e6,
            results[113].as_secs_f64() * 1e6
        );
    }
}
