// A patch interpolated between three rows of moving color controls.
fn hash(cell: vec2f) -> f32 {
    let p = fract(vec3f(cell.xyx) * vec3f(.1031, .11369, .13787));
    let q = p + dot(p, p.yzx + 19.19);
    return fract((q.x + q.y) * q.z);
}

fn row(a: vec3f, b: vec3f, c: vec3f, x: f32) -> vec3f {
    return mix(mix(a, b, smoothstep(0., .5, x)), c, smoothstep(.5, 1., x));
}

// Each cell owns a single particle with independent position and pulse.
fn sparks(p: vec2f, t: f32) -> f32 {
    let cell = floor(p);
    let phase = 6.283 * hash(cell);
    let offset = vec2f(cos(phase + t), sin(phase * 3. + t)) * .29;
    let delta = fract(p) - .5 - offset;
    let r2 = dot(delta, delta);
    return (exp(-1100. * r2) + .16 * exp(-90. * r2)) * (.56 + .44 * sin(phase - t * 2.));
}

fn shade(uv: vec2f) -> vec4f {
    let t = frame.time * .35;
    let p = uv + vec2f(.09 * sin(uv.y * 6. + t), .14 * sin(uv.x * 5. + t) + .06 * cos(uv.x * 12. - 2. * t));
    let ink = vec3f(.024, .03, .105);
    let a = row(ink, vec3f(.115,.08,.33), ink, p.x);
    let b = row(vec3f(.034,.17,.29), vec3f(.16,.97,.93), vec3f(.5,.22,.97), p.x);
    let c = row(ink, vec3f(.45,.09,.42), vec3f(.99,.37,.24), p.x);
    let mesh = row(a,b,c,p.y);
    let sheet = pow(max(0., 1. - abs(p.y - .53) * 6.), 5.);
    let grid = uv * frame.resolution / (48. * frame.scale);
    let dust = sparks(grid + vec2f(.4, t), t) + .6 * sparks(grid * .5 + vec2f(0., t*.6), t*.7);
    let grain = hash(floor(uv * frame.resolution)) - .5;
    return vec4f(mesh + .28 * sheet + dust + grain * .035, 1.);
}
