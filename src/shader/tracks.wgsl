struct Time { resolution:vec2f, time:f32, scale:f32, padding:vec4f }
struct Track { start_rect:vec4f, to:vec4f, tint:vec4f, timing:vec4f }
@group(0) @binding(0) var<uniform> clock:Time;
@group(0) @binding(1) var<storage, read> tracks:array<Track>;
struct Out {
    @builtin(position) xy:vec4f,
    @location(0) color:vec4f,
    @location(1) local:vec2f,
    @location(2) size:vec2f,
    @location(3) radius:f32
}
@vertex fn canto_vertex(@builtin(vertex_index) i:u32,@builtin(instance_index) instance:u32)->Out{
    let corners=array<vec2f,4>(vec2f(-1.,-1.), vec2f(1.,-1.),vec2f(-1.,1.),vec2f(1.,1.));
    let item=tracks[instance];
    let progress=max(0.,(clock.time-item.timing.x)/item.timing.y);
    let t=0.5-0.5*cos(progress*3.14159265);
    let box=mix(item.start_rect,item.to,t)*clock.scale;
    let half_size=box.zw*0.5;
    let v=corners[i]*(half_size+1.);
    let clip=(box.xy+half_size+v)/clock.resolution*2.-1.;
    return Out(vec4f(clip.x,-clip.y,0.,1.),item.tint,v,half_size,item.timing.z*clock.scale);
}
@fragment fn canto_fragment(input:Out)->@location(0) vec4f{
    let r=min(input.radius,min(input.size.x,input.size.y));
    let q=abs(input.local)-input.size+r;
    let dist=length(max(q,vec2f(0.)))+min(0.,max(q.x,q.y))-r;
    let a=clamp(0.5-dist,0.,1.)*input.color.a;
    return vec4f(input.color.rgb*a,a);
}
