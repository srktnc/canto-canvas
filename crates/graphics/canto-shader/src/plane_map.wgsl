struct Basis { a: vec4f, b: vec4f }
@group(0) @binding(0) var<uniform> basis: Basis;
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
    let p = vec3f(uv, 1.);
    let x = dot(basis.a.xyz, p);
    let y = dot(vec3f(basis.a.w, basis.b.xy), p);
    let w = dot(basis.b.zw, uv) + 1.;
    return Vertex(vec4f(2.*x-w, w-2.*y, 0., w), uv);
}
@fragment fn canto_fragment(in: Vertex) -> @location(0) vec4f {
    return textureSample(card, filter_card, in.uv);
}
