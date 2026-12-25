struct Camera {
    resolution: vec2f,
    rotation: vec2f,
    focal: f32,
    depth: f32,
    scale: f32,
    padding: f32,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var card: texture_2d<f32>;
@group(0) @binding(2) var filter_card: sampler;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}
@vertex fn canto_vertex(@builtin(vertex_index) i: u32) -> Vertex {
    let corners = array<vec2f, 6>(
        vec2f(0., 0.), vec2f(0., 1.), vec2f(1., 0.),
        vec2f(1., 0.), vec2f(0., 1.), vec2f(1., 1.)
    );
    let uv = corners[i];
    let p = (uv - 0.5) * camera.resolution * camera.scale;
    let sx = sin(camera.rotation.x);
    let cx = cos(camera.rotation.x);
    let sy = sin(camera.rotation.y);
    let cy = cos(camera.rotation.y);
    let rotated = vec3f(p.x * cy + p.y * sx * sy, p.y * cx, p.y * sx * cy - p.x * sy);
    // Let the rasterizer divide by w and perspective-correct the UVs.
    let w = 1. - (rotated.z + camera.depth) / camera.focal;
    return Vertex(vec4f(rotated.xy * vec2f(2., -2.) / camera.resolution, 0., w), uv);
}
@fragment fn canto_fragment(in: Vertex) -> @location(0) vec4f {
    return textureSample(card, filter_card, in.uv);
}
