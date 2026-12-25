// A curved interpolation grid with fixed corner colors and a movable center.
fn shade(uv: vec2f) -> vec4f {
    let interior = 16. * uv.x * uv.y * (1. - uv.x) * (1. - uv.y);
    let bend = vec2f(sin(uv.y*4.+frame.time), cos(uv.x*4.+frame.time));
    let p = clamp(uv + bend * (0.14 * interior), vec2f(0.), vec2f(1.));
    let s = p*p*(vec2f(3.)-2.*p);
    let base = mix(mix(c0,c1,s.x),mix(c3,c2,s.x),s.y);
    let d = (uv - frame.pointer) * vec2f(1.5,1.);
    let glow = exp(-5. * dot(d,d)) * interior;
    return mix(base,c4,glow);
}
