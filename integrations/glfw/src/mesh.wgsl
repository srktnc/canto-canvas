struct Camera {
    transform: mat4x4f,
    normal_matrix: mat4x4f,
    selected: u32,
}
@group(0) @binding(0) var<storage,read> nodes: array<Camera>;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
}
@vertex fn project(@location(0) point: vec3f, @location(1) normal: vec3f, @location(2) node:u32, @builtin(vertex_index) i:u32) -> Vertex {
    let camera = nodes[node];
    let light = normalize(vec3f(0.4,0.9,0.35));
    let tint = mix(vec3f(0.12,0.38,0.95),vec3f(0.42,0.96,0.77),point.y*0.5+0.5);
    let color = tint*(0.38+0.62*abs(dot(normalize((camera.normal_matrix * vec4f(normal,0.)).xyz),light)));
    return Vertex(camera.transform*vec4f(point,1.),select(color,vec3f(1.,0.64,0.18),i/3u==camera.selected));
}
@fragment fn shade(vertex:Vertex) -> @location(0) vec4f {return vec4f(vertex.color,1.);}

@group(1) @binding(0) var<uniform> factor: vec4f;
@group(1) @binding(1) var albedo: texture_2d<f32>;
@group(1) @binding(2) var surface_sampler: sampler;
struct Surface {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) tint: vec3f,
    @location(2) @interpolate(flat) illumination: f32,
    @location(3) @interpolate(flat) selected: u32,
}
@vertex fn material_project(@location(0) point:vec3f,@location(1) normal:vec3f,
    @location(2) node:u32,@location(3) uv:vec2f,@builtin(vertex_index) i:u32)->Surface {
    let camera = nodes[node];
    let light = normalize(vec3f(0.4,0.9,0.35));
    let shade_amount = 0.38+0.62*abs(dot(normalize((camera.normal_matrix * vec4f(normal,0.)).xyz),light));
    let tint = mix(vec3f(0.12,0.38,0.95),vec3f(0.42,0.96,0.77),point.y*0.5+0.5);
    return Surface(camera.transform*vec4f(point,1.),uv,tint*shade_amount,shade_amount,
                   select(0u,1u,i/3u==camera.selected));
}
// The host presents a linear UNORM attachment with display-encoded colors.
@fragment fn material_shade(v:Surface)->@location(0) vec4f {
    let rgb=clamp(textureSample(albedo,surface_sampler,v.uv).rgb*factor.rgb*v.illumination,vec3f(0.),vec3f(1.));
    let encoded=select(1.055*pow(rgb,vec3f(1./2.4))-0.055,12.92*rgb,rgb<=vec3f(0.0031308));
    let base=select(encoded,v.tint,factor.a<0.);
    return vec4f(select(base,vec3f(1.,0.64,0.18),v.selected!=0u),1.);
}
