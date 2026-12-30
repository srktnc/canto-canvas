struct Camera {
    transform: mat4x4f,
    normal_matrix: mat4x4f,
    selected: u32,
    pbr:u32,
    first_target:u32,
    target_count:u32,
    model:mat4x4f,
    eye:vec4f,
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
    metallic:f32,
    roughness:f32,
    normal_scale:f32,
}
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var albedo: texture_2d<f32>;
@group(1) @binding(2) var surface_sampler: sampler;
@group(1) @binding(3) var packed_map: texture_2d<f32>;
@group(1) @binding(4) var packed_sampler: sampler;
@group(1) @binding(5) var normal_map: texture_2d<f32>;
@group(1) @binding(6) var normal_sampler: sampler;
struct Surface {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) tint: vec3f,
    @location(2) @interpolate(flat) illumination: f32,
    @location(3) @interpolate(flat) selected: u32,
    @location(4) @interpolate(flat) face: u32,
    @location(5) normal:vec3f,
    @location(6) tangent:vec4f,
    @location(7) to_eye:vec3f,
    @location(8) map_uv:vec4f,
    @location(9) @interpolate(flat) pbr:u32,
}
fn surface(point:vec3f,normal:vec3f,node:u32,uv:vec2f,packed_uv:vec2f,normal_uv:vec2f,tangent:vec4f,i:u32)->Surface {
    let camera = nodes[node];
    let light = normalize(vec3f(0.4,0.9,0.35));
    let shade_amount = 0.38+0.62*abs(dot(normalize((camera.normal_matrix * vec4f(normal,0.)).xyz),light));
    let tint = mix(vec3f(0.12,0.38,0.95),vec3f(0.42,0.96,0.77),point.y*0.5+0.5);
    let world = (camera.model*vec4f(point,1.)).xyz;
    let n = (camera.normal_matrix*vec4f(normal,0.)).xyz;
    let t = (camera.model*vec4f(tangent.xyz,0.)).xyz;
    return Surface(camera.transform*vec4f(point,1.),uv,tint*shade_amount,shade_amount,
                   select(0u,1u,i/3u==camera.selected), i/3u+1u,n,vec4f(t,tangent.w),camera.eye.xyz-world,vec4f(packed_uv,normal_uv),camera.pbr);
}
@vertex fn material_project(@location(0) point:vec3f,@location(1) normal:vec3f,
    @location(2) node:u32,@location(3) uv:vec2f,@location(4) packed_uv:vec2f,
    @location(5) normal_uv:vec2f,@location(6) tangent:vec4f,@builtin(vertex_index) i:u32)->Surface {
    return surface(point,normal,node,uv,packed_uv,normal_uv,tangent,i);
}

struct Influence {
    ids: vec4u,
    weights: vec4f,
    extra_ids: vec4u,
    extra_weights: vec4f,
}
@group(0) @binding(1) var<storage,read> influences:array<Influence>;
@group(0) @binding(2) var<storage,read> joints:array<mat4x4f>;
fn weighted(ids:vec4u,w:vec4f)->mat4x4f{
    return joints[ids.x]*w.x+joints[ids.y]*w.y+joints[ids.z]*w.z+joints[ids.w]*w.w;
}
fn skin_surface(point:vec3f,normal:vec3f,node:u32,uv:vec2f,packed_uv:vec2f,normal_uv:vec2f,tangent:vec4f,i:u32)->Surface {
    let a=influences[i];
    if !any(a.weights>vec4f(0.)) && !any(a.extra_weights>vec4f(0.)){
        return surface(point,normal,node,uv,packed_uv,normal_uv,tangent,i);
    }
    var skin=weighted(a.ids,a.weights);
    if any(a.extra_weights>vec4f(0.)){skin+=weighted(a.extra_ids,a.extra_weights);}
    let x=skin[0].xyz;
    let y=skin[1].xyz;
    let z=skin[2].xyz;
    let cofactor=mat3x3f(cross(y,z),cross(z,x),cross(x,y));
    let handedness=select(-1.,1.,dot(x,cofactor[0])>=0.);
    let n=cofactor*normal*handedness;
    let t=vec4f(mat3x3f(x,y,z)*tangent.xyz,tangent.w*handedness);
    return surface((skin*vec4f(point,1.)).xyz,select(normal,n,dot(n,n)>1e-16),node,uv,packed_uv,normal_uv,t,i);
}

@vertex fn skin_project(@location(0) point:vec3f,@location(1) normal:vec3f,
    @location(2) node:u32,@location(3) uv:vec2f,@location(4) packed_uv:vec2f,
    @location(5) normal_uv:vec2f,@location(6) tangent:vec4f,@builtin(vertex_index) i:u32)->Surface {
    return skin_surface(point,normal,node,uv,packed_uv,normal_uv,tangent,i);
}

struct Delta {point:vec3f,normal:vec3f,tangent:vec3f}
struct Target {base:u32,weight:f32}
@group(0) @binding(3) var<storage,read> deltas:array<Delta>;
@group(0) @binding(4) var<storage,read> targets:array<Target>;
fn morph(point:vec3f,normal:vec3f,tangent:vec3f,node:u32,i:u32)->Delta{
    var out=Delta(point,normal,tangent);
    let first=nodes[node].first_target;
    for(var j=0u;j<nodes[node].target_count;j++){
        let t=targets[first+j];
        if t.weight!=0. {
            let d=deltas[t.base+i];
            out.point+=d.point*t.weight;
            out.normal+=d.normal*t.weight;
            out.tangent+=d.tangent*t.weight;
        }
    }
    if dot(out.normal,out.normal)<1e-16 {out.normal=normal;}
    return out;
}
@vertex fn morph_project(@location(0) point:vec3f,@location(1) normal:vec3f,
    @location(2) node:u32,@location(3) uv:vec2f,@location(4) packed_uv:vec2f,
    @location(5) normal_uv:vec2f,@location(6) tangent:vec4f,@location(7) source_index:u32,@builtin(vertex_index) i:u32)->Surface {
    let d=morph(point,normal,tangent.xyz,node,source_index);
    return surface(d.point,d.normal,node,uv,packed_uv,normal_uv,vec4f(d.tangent,tangent.w),i);
}
@vertex fn morph_skin_project(@location(0) point:vec3f,@location(1) normal:vec3f,
    @location(2) node:u32,@location(3) uv:vec2f,@location(4) packed_uv:vec2f,
    @location(5) normal_uv:vec2f,@location(6) tangent:vec4f,@location(7) source_index:u32,@builtin(vertex_index) i:u32)->Surface {
    let d=morph(point,normal,tangent.xyz,node,source_index);
    return skin_surface(d.point,d.normal,node,uv,packed_uv,normal_uv,vec4f(d.tangent,tangent.w),i);
}

// GGX distribution, correlated Smith visibility and Schlick Fresnel.
fn direct(n:vec3f, v:vec3f, l:vec3f, base:vec3f, metal:f32, rough:f32)->vec3f {
    let h=normalize(l+v);
    let nv=max(dot(n,v),0.001);
    let nl=saturate(dot(n,l));
    let nh=saturate(dot(n,h));
    let vh=saturate(dot(v,h));
    let a=rough*rough;
    let a2=a*a;
    let d=nh*nh*(a2-1.)+1.;
    let distribution=a2/(3.14159265*d*d);
    let visibility=0.5/max(nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2),0.00001);
    let f0=mix(vec3f(0.04),base,metal);
    let f=f0+(1.-f0)*pow(1.-vh,5.);
    return nl*((1.-f)*(1.-metal)*base/3.14159265+f*distribution*visibility);
}

fn studio(n:vec3f, v:vec3f, base:vec3f, metal:f32, rough:f32)->vec3f {
    let key=direct(n,v,normalize(vec3f(-0.55,0.8,0.7)),base,metal,rough);
    let fill=direct(n,v,normalize(vec3f(0.8,0.25,0.5)),base,metal,rough);
    let r=reflect(-v,n);
    let sky=mix(vec3f(0.085,0.07,0.065),vec3f(0.45,0.57,0.78),r.y*0.5+0.5);
    let strip=pow(saturate(dot(r,normalize(vec3f(-0.3,0.65,0.7)))),mix(80.,4.,rough));
    let ambient=0.18*base*(1.-metal)+(sky+strip*3.*(1.-rough))*mix(vec3f(0.04),base,metal);
    let radiance=key*vec3f(3.2,3.0,2.8)+fill*vec3f(1.2,1.55,1.9)+ambient;
    return radiance/(1.+radiance);
}

// The host presents a linear UNORM attachment with display-encoded colors.
fn lit(v:Surface,texel:vec4f)->vec3f {
    let factor=material.factor;
    var rgb=clamp(texel.rgb*factor.rgb*v.illumination,vec3f(0.),vec3f(1.));
    let dx=-dpdx(v.to_eye);
    let dy=-dpdy(v.to_eye);
    let ux=dpdx(v.map_uv);
    let uy=dpdy(v.map_uv);
    if v.pbr!=0u && factor.a>=0. {
        let maps=textureSampleGrad(packed_map,packed_sampler,v.map_uv.xy,ux.xy,uy.xy);
        let metal=saturate(material.metallic*maps.b);
        let rough=clamp(material.roughness*maps.g,0.06,1.);
        let view=normalize(v.to_eye);
        var n=normalize(v.normal);
        if material.normal_scale!=0. {
            let local=textureSampleGrad(normal_map,normal_sampler,v.map_uv.zw,ux.zw,uy.zw).xyz*2.-1.;
            var t=v.tangent.xyz;
            var hand=v.tangent.w;
            if hand==0. {
                let determinant=ux.z*uy.w-ux.w*uy.z;
                t=(dx*uy.w-dy*ux.w)*sign(determinant);
                let bitangent=(dy*ux.z-dx*uy.z)*sign(determinant);
                hand=sign(dot(cross(n,t),bitangent));
            }
            t=t-n*dot(n,t);
            if dot(t,t)>1e-20 && hand!=0. {
                t=normalize(t);
                let b=cross(n,t)*hand;
                n=normalize((t*local.x+b*local.y)*material.normal_scale+n*local.z);
            }
        }
        if dot(n,view)<0. {n=-n;}
        rgb=studio(n,view,texel.rgb*factor.rgb,metal,rough);
    }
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
    let color=lit(v,texel);
    if (material.cutoff>=0. && alpha<material.cutoff) || (material.blend>0. && alpha<=0.) {
        discard;
    }
    return Coverage(vec4f(color,select(1.,alpha,material.blend>0.)),v.face);
}
