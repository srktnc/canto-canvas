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

struct Material {
    factor: vec4f,
    cutoff: f32,
    blend: f32,
}
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var albedo: texture_2d<f32>;
@group(1) @binding(2) var surface_sampler: sampler;
struct Surface {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) tint: vec3f,
    @location(2) @interpolate(flat) illumination: f32,
    @location(3) @interpolate(flat) selected: u32,
    @location(4) @interpolate(flat) face: u32,
}
@vertex fn material_project(@location(0) point:vec3f,@location(1) normal:vec3f,
    @location(2) node:u32,@location(3) uv:vec2f,@builtin(vertex_index) i:u32)->Surface {
    let camera = nodes[node];
    let light = normalize(vec3f(0.4,0.9,0.35));
    let shade_amount = 0.38+0.62*abs(dot(normalize((camera.normal_matrix * vec4f(normal,0.)).xyz),light));
    let tint = mix(vec3f(0.12,0.38,0.95),vec3f(0.42,0.96,0.77),point.y*0.5+0.5);
    return Surface(camera.transform*vec4f(point,1.),uv,tint*shade_amount,shade_amount,
                   select(0u,1u,i/3u==camera.selected), i/3u+1u);
}
// The host presents a linear UNORM attachment with display-encoded colors.
fn lit(v:Surface,texel:vec4f)->vec3f {
    let factor=material.factor;
    let rgb=clamp(texel.rgb*factor.rgb*v.illumination,vec3f(0.),vec3f(1.));
    let encoded=select(1.055*pow(rgb,vec3f(1./2.4))-0.055,12.92*rgb,rgb<=vec3f(0.0031308));
    let base=select(encoded,v.tint,factor.a<0.);
    return select(base,vec3f(1.,0.64,0.18),v.selected!=0u);
}
@fragment fn material_shade(v:Surface)->@location(0) vec4f {
    return vec4f(lit(v,textureSample(albedo,surface_sampler,v.uv)),1.);
}

struct Coverage {
    @location(0) color:vec4f,
    @location(1) face:u32,
}
@fragment fn coverage(v:Surface)->Coverage {
    let texel=textureSample(albedo,surface_sampler,v.uv);
    let alpha=texel.a*material.factor.a;
    if (material.cutoff>=0. && alpha<material.cutoff) || (material.blend>0. && alpha<=0.) {
        discard;
    }
    return Coverage(vec4f(lit(v,texel),select(1.,alpha,material.blend>0.)),v.face);
}
