@group(0) @binding(0) var<uniform> camera: vec4f;
struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
    @location(1) height: f32,
}
@vertex fn vertex(@builtin(vertex_index) id:u32,@builtin(instance_index) cell:u32)->Vertex {
    let x=f32(cell%9u)-4.;
    let z=f32(cell/9u)-4.;
    let radius=length(vec2f(x,z));
    let height=0.42+3.5*exp(-radius*radius*0.105)+0.28*sin(x*4.1+z*7.2);
    let face=id/6u;
    let axis=face/2u;
    let s=select(-1.,1.,face%2u==1u);
    let corner=array<u32,6>(0u,1u,2u,2u,1u,3u)[id%6u];
    var p=vec3f(0.);
    p[axis]=s;
    p[(axis+1u)%3u]=f32(corner&1u)*2.-1.;
    p[(axis+2u)%3u]=f32(corner>>1u)*2.-1.;
    let pos=vec3f(x+p.x*.466,(p.y+1.)*.5*height-1.55,z+p.z*.466);
    let yaw=camera.x;
    let pitch=camera.y;
    let side=pos.x*cos(yaw)-pos.z*sin(yaw);
    let back=pos.x*sin(yaw)+pos.z*cos(yaw);
    let up=pos.y*cos(pitch)+back*sin(pitch);
    let depth=back*cos(pitch)-pos.y*sin(pitch)+19.;
    let zoom=min(1.,camera.z)*2.65;
    let projected=vec4f(side*zoom/camera.z,(up+0.95)*zoom,depth*1.01-1.01,depth);
    var normal=vec3f(0.);
    normal[axis]=s;
    let light=.45+.55*dot(normal,normalize(vec3f(.43,.82,-.36)));
    let tint=mix(vec3f(.19,.44,.48),vec3f(.71,.91,.83),smoothstep(0.,3.,height));
    let ink=select(tint,vec3f(1.,.65,.28),radius<1.5);
    return Vertex(projected,ink*light,p.y);
}
@fragment fn fragment(in:Vertex)->@location(0) vec4f{
    return vec4f(in.color*(.82+.18*in.height),1.);
}
