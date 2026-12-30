@group(0) @binding(0) var atlas:texture_2d<f32>;
struct Vertex{
    @builtin(position) pos:vec4f,
    @location(0) uv:vec2f,
    @location(1) color:vec4f,
}
@vertex fn vs(@builtin(vertex_index) i:u32,@location(0) bounds:vec4f,
              @location(1) cell:vec4f,@location(2) color:vec4f)->Vertex{
    let corner=vec2f(f32(i&1u),f32(i>>1u));
    return Vertex(vec4f(bounds.xy+corner*bounds.zw,0.,1.),cell.xy+corner*cell.zw,color);
}
@fragment fn fs(in:Vertex)->@location(0) vec4f{
    return in.color*textureLoad(atlas,vec2i(in.uv),0).r;
}
