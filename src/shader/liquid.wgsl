// Pointer-driven lens with wavelength separation and a soft highlight pass.
fn shade(uv: vec2f) -> vec4f {
    let px = frame.scale / frame.resolution;
    let d = (uv - frame.pointer) / px;
    let radius = max(1., .27 * min(frame.resolution.x, frame.resolution.y) / frame.scale);
    let r = length(d) / radius;
    let edge = 1. - smoothstep(.986, 1., r);
    let normal = d / radius;
    let ripple = sin(r * 28. - 3. * frame.time) * 2.5 * exp(-abs(r - 1.) * 4.);
    let bend = edge * (-.34 + .53 * pow(min(r, 1.), 6.)) * radius;
    let shift = px * normal * (bend + ripple) * (1. + frame.controls.x);
    let q = uv + shift;
    let center = sample_source(q);
    let glass = vec3f(sample_source(q + .07 * shift).r, center.g, sample_source(q - .07 * shift).b);
    // Sparse spiral bright pass. Keep alpha from the displaced sample.
    var glow = vec3f(0.);
    for (var i = 0; i < 12; i++) {
        let a = f32(i) * 2.399963;
        let offset = vec2f(cos(a),sin(a)) * px * (3. + f32(i) * 1.25);
        glow += max(sample_source(q + offset).rgb - vec3f(.72), vec3f(0.));
    }
    let rim = exp(-abs(r - .993) * 100.) * (.34 - .19 * normal.y);
    return vec4f(glass + rim + glow * (.11 + frame.controls.y), center.a);
}
