// Local coordinates are physical pixels. Inflate by one pixel so that
// subpixel edges and the outside half of the AA fringe are rasterized.
@group(0) @binding(0) var<uniform> translation: vec2f;

struct Vertex {
    @builtin(position) pos: vec4f,
    @location(0) local: vec2f,
    @location(1) @interpolate(flat) shape: vec4f,
    @location(2) @interpolate(flat) fill: vec4f,
    @location(3) @interpolate(flat) stroke: vec4f,
}

@vertex fn vs(
    @builtin(vertex_index) i: u32,
    @location(0) center: vec2f,
    @location(1) size: vec2f,
    @location(2) axes: vec4f,
    @location(3) params: vec2f,
    @location(4) fill: vec4f,
    @location(5) stroke: vec4f,
) -> Vertex {
    let signs = vec2f(f32(i & 1u), f32(i >> 1u)) * 2. - 1.;
    let p = signs * (size + 1.);
    // Reject whole instances before interpolation, including the AA border.
    // Absolute axes cover rotated and translated boxes conservatively.
    let reach = abs(axes.xy) * (size.x + 1.) + abs(axes.zw) * (size.y + 1.);
    let outside = any(abs(center + translation) > vec2f(1.00001) + reach);
    let xy = center + axes.xy * p.x + axes.zw * p.y;
    return Vertex(vec4f(select(xy + translation, vec2f(2.), outside), 0., 1.), p, vec4f(size, params), fill, stroke);
}

fn distance_to_box(p: vec2f, half_size: vec2f, radius: f32) -> f32 {
    // Keep neighboring fragments on the same path near rounded corners.
    let q = abs(p) - half_size + radius;
    return length(max(q, vec2f(0.))) + min(max(q.x, q.y), 0.) - radius;
}

@fragment fn fs(in: Vertex) -> @location(0) vec4f {
    let half_size = in.shape.xy;
    let radius = in.shape.z;
    let width = in.shape.w;
    let d = distance_to_box(in.local, half_size, radius);
    let cover = clamp(0.5 - d, 0., 1.);
    var pixel = in.fill * cover;
    if width > 0. {
        // For a concentric inset the corner center is unchanged. Only
        // strokes wider than the radius need a second distance calculation.
        var inner = d + width;
        if width > radius {
            inner = distance_to_box(in.local, half_size - width, 0.);
        }
        let band = clamp(cover - clamp(0.5 - inner, 0., 1.), 0., 1.);
        pixel += (in.stroke - in.fill * in.stroke.a) * band;
    }
    return pixel;
}
