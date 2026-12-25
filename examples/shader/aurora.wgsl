// The engine supplies frame.resolution in pixels, normalized frame.pointer,
// and frame.time in seconds. UV origin is the top-left corner.
fn hash(p: vec2f) -> f32 {
    var q = fract(p.xyx * vec3f(0.1031, 0.1137, 0.1379));
    q += dot(q, q.yzx + 19.19);
    return fract((q.x + q.y) * q.z);
}

fn noise(x: f32, seed: f32) -> f32 {
    let a = floor(x);
    return mix(hash(vec2f(a, seed)), hash(vec2f(a + 1., seed)), smoothstep(0., 1., fract(x)));
}

fn ridge(x: f32, seed: f32) -> f32 {
    var h = 0.;
    var weight = 0.12;
    var f = x * 6.;
    for(var i = 0; i < 9; i++) {
        h += weight * abs(2. * noise(f, seed) - 1.);
        f *= 2.07;
        weight *= 0.52;
    }
    return h;
}

fn shade(uv: vec2f) -> vec4f {
    let t = frame.time * 0.34;
    let x = uv.x;
    let y = uv.y;
    let aspect = frame.resolution.x / frame.resolution.y;
    let p = vec2f(x * aspect, y);
    var color = mix(vec3f(0.022, 0.036, 0.102), vec3f(0.21, 0.31, 0.54), y);
    let star = p * 66.;
    let starId = floor(star);
    let center = vec2f(hash(starId), hash(starId.yx + 4.));
    let size = length(fract(star) - center);
    color += smoothstep(0.77, 1., hash(starId + 44.)) * exp(-size * 25.) *
        (0.85 + 0.15 * sin(7. * t + starId.x));
    let cursor = frame.pointer - 0.5;
    let bend = 0.19 * cursor.y * exp(-22. * pow(abs(x - frame.pointer.x), 2.));
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let wave = x + 0.09 * sin(5.7*x - t*0.38 + k*0.4) + cursor.x*0.17;
        let line = 0.46 + 0.07*k - 0.24*x + 0.11*sin(6.5*wave + t + k*0.5)
                 + 0.054*sin(16.*wave - t*0.86) + bend;
        let z = line - y;
        let beam = 0.5 + noise(x*52. + t*1.3, k) * 0.45 + noise(x*415. + t, k) * 0.25;
        let strength = (0.61 + 0.39*sin(wave*13. + k + t)) * smoothstep(0.08, 0.64, x);
        let hue = mix(vec3f(0.10, 0.91, 0.72), vec3f(0.65, 0.21, 0.96),
                      smoothstep(-0.04, 0.26, z + k*0.045 + 0.07*sin(14.*wave)));
        let glow = smoothstep(-0.03, 0.021, z) * exp(-max(z, 0.) * 6.5);
        color += strength * hue * (beam*glow + 0.28*exp(-abs(z)*33.));
    }
    color += exp(-abs(y-0.69)*12.) * vec3f(0.47, 0.16, 0.19);
    let moon = length(p - vec2f(0.28*aspect,0.54));
    color += vec3f(0.9,0.58,0.32) * (exp(-moon*12.)*0.44 + 1.-smoothstep(0.042,0.044,moon));
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        let horizon = 0.79 + k*0.087 - ridge(x, k+1.) - 0.4*abs(x-0.44)*k*0.18;
        let stone = mix(vec3f(0.12, 0.15, 0.31), vec3f(0.018, 0.025, 0.053), k/3.);
        let haze = exp(-max(y-horizon,0.)*13.) * (1. - k/3.);
        color = mix(color, stone + haze*vec3f(0.15,0.1,0.14), smoothstep(horizon,horizon+0.0015,y));
    }
    color += (hash(uv * frame.resolution)-0.5)*0.02;
    return vec4f(color,1.);
}
