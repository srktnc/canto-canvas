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
