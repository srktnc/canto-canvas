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
    @location(0) rect: vec4f,
    @location(1) axes: vec4f,
    @location(2) params: vec2f,
    @location(3) fill: vec4f,
    @location(4) stroke: vec4f,
) -> Vertex {
    let signs = vec2f(f32(i & 1u), f32(i >> 1u)) * 2. - 1.;
    let p = signs * (rect.zw + 1.);
    let xy = rect.xy + axes.xy * p.x + axes.zw * p.y;
    return Vertex(vec4f(xy + translation, 0., 1.), p, vec4f(rect.zw, params), fill, stroke);
}

fn distance_to_box(p: vec2f, half_size: vec2f, radius: f32) -> f32 {
    let edge = abs(p) - half_size;
    let q = edge + radius;
    // Outside the corner quadrants the distance is just the nearer edge.
    if min(q.x, q.y) <= 0. {
        return max(edge.x, edge.y);
    }
    return length(q) - radius;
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
