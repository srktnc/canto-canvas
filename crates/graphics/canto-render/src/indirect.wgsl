struct Tile { bounds: vec4f, premultiplied: vec4f }
@group(0) @binding(0) var<storage, read> tiles: array<Tile>;
@group(0) @binding(1) var<storage, read> order: array<u32>;
struct Vertex { @builtin(position) pos: vec4f, @location(0) color: vec4f }
@vertex fn vs(@builtin(vertex_index) vertex:u32,@builtin(instance_index) item:u32)->Vertex{
    let t = tiles[order[item]];
    let xy = mix(t.bounds.xy,t.bounds.zw,vec2f(f32(vertex&1u),f32(vertex>>1u)));
    return Vertex(vec4f(xy,0.,1.),t.premultiplied);
}
@fragment fn fs(in:Vertex)->@location(0) vec4f {return in.color;}
