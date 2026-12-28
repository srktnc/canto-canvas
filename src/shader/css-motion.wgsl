struct Frame { resolution:vec2f, seconds:f32, scale:f32, pad:vec4f }
struct Track {
    bounds:vec4f, pivot:vec4f, timing:vec4f, curve:vec4f,
    base:vec4f, first:vec4f, last:vec4f,
    tint:vec4f, from_color:vec4f, to_color:vec4f, alpha:vec4f
}
@group(0) @binding(0) var<uniform> frame:Frame;
@group(0) @binding(1) var<storage,read> data:array<Track>;
struct Out{
    @builtin(position) position:vec4f,
    @location(0) color:vec4f,
    @location(1) local:vec2f,
    @location(2) shape:vec3f,
}
fn ease(x:f32,c:vec4f)->f32{
    if x==0. || x==1. || all(c==vec4f(0.)){return x;}
    var lo=0.; var hi=1.; var q=vec2f(0.);
    for(var j=0;j<16;j++){
        let t=(lo+hi)*.5; let u=1.-t;
        q=3.*u*t*(u*c.xy+t*c.zw)+vec2f(t*t*t);
        if q.x<x {lo=t;}else{hi=t;}
    }
    return q.y;
}
@vertex fn canto_vertex(@builtin(vertex_index) i:u32,@builtin(instance_index) instance:u32)->Out{
    let box=data[instance];
    let flags=u32(box.timing.w);
    let time=select(frame.seconds,0.,(flags&16u)!=0u);
    let phase=(time-box.timing.x)/box.timing.y;
    let count=box.timing.z;
    let done=count>=0. && phase>=count;
    var pose=box.base;var color=box.tint;var alpha=box.pivot.w;
    if count!=0. && (phase>=0. || (flags&8u)!=0u) && (!done || (flags&4u)!=0u){
        let cycle=select(floor(max(phase,0.)),ceil(count)-1.,done);
        var t=select(max(phase,0.),count,done)-cycle;
        if ((flags&2u)!=0u)!=((flags&1u)!=0u && (u32(cycle)&1u)!=0u){t=1.-t;}
        if (flags&32u)!=0u {
            t=min(1.,(floor(t*box.curve.x)+box.curve.y)/box.curve.z);
        } else {
            t=ease(t,box.curve);
        }
        pose=mix(box.first,box.last,t);
        color=mix(box.from_color,box.to_color,t);
        color=clamp(color,vec4f(0.),vec4f(clamp(color.a,0.,1.)));
        alpha=clamp(mix(box.alpha.x,box.alpha.y,t),0.,1.);
    }
    let corners=array<vec2f,4>(vec2f(-1.,-1.),vec2f(1.,-1.),vec2f(-1.,1.),vec2f(1.,1.));
    let size=box.bounds.zw*.5;
    let extent=size*abs(pose.w)*frame.scale;
    let delta=corners[i]*(extent+1.);
    let v=(box.bounds.xy+size-box.pivot.xy)*pose.w+delta*sign(pose.w)/frame.scale;
    let c=cos(pose.z);let s=sin(pose.z);
    let xy=(box.pivot.xy+pose.xy+vec2f(c*v.x-s*v.y,s*v.x+c*v.y))*frame.scale;
    let clip=xy/frame.resolution*2.-1.;
    return Out(vec4f(clip.x,-clip.y,0.,1.),color*alpha,delta,vec3f(extent,box.pivot.z*abs(pose.w)*frame.scale));
}
@fragment fn canto_fragment(v:Out)->@location(0) vec4f{
    let r=min(v.shape.z,min(v.shape.x,v.shape.y));
    let q=abs(v.local)-v.shape.xy+r;
    let dist=length(max(q,vec2f(0.)))+min(0.,max(q.x,q.y))-r;
    return v.color*clamp(.5-dist,0.,1.);
}
