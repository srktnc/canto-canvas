@group(0) @binding(0) var source: texture_2d<f32>;

@vertex fn fullscreen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = array(vec2f(-1., -1.), vec2f(3., -1.), vec2f(-1., 3.));
    return vec4f(p[i], 0., 1.);
}

// Measure overlap in integer units of 1/dst per axis. This covers partial
// texels on odd edges and keeps one-pixel axes intact. The sRGB input and
// target views decode and encode RGB around this linear-light average.
@fragment fn downsample(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let src = textureDimensions(source, 0);
    let dst = max(src / 2u, vec2u(1));
    let lo = vec2u(p.xy) * src;
    let hi = lo + src;
    let first = lo / dst;
    let last = (hi - 1u) / dst;
    var total = vec4f(0.);
    for (var y = first.y; y <= last.y; y++) {
        for (var x = first.x; x <= last.x; x++) {
            let a = vec2u(x, y) * dst;
            let weight = min(hi, a + dst) - max(lo, a);
            total += textureLoad(source, vec2i(i32(x), i32(y)), 0) * f32(weight.x * weight.y);
        }
    }
    return total / f32(src.x * src.y);
}
