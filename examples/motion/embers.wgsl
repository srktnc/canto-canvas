fn hash(cell: vec2f) -> f32 {
    return fract(sin(dot(cell, vec2f(123.43,56.29))) * 3574.17);
}
fn shade(uv: vec2f) -> vec4f {
    let t = frame.time * 1.04719755;
    let p = (uv - vec2f(0.5,0.5)) * vec2f(1.85,1.);
    let angle = atan2(p.y, p.x);
    let radius = length(p);
    let bloom = exp(-3.3 * radius) * (0.92 + 0.08 * sin(angle*9. - t*2.));
    let field = vec3f(0.047,0.036,0.095) + bloom * vec3f(0.47,0.10,0.3);
    let edge = vec3f(0.075,0.041,0.16) * exp(-4. * length(p-vec2f(0.86,-0.35)));
    var color = field + edge;
    // One particle per cell, with phase and radius seeded by its stable ID.
    for (var i=0;i<3;i++){
        let layer=f32(i);
        let grid=p*(14.+7.*layer)+vec2f(layer*3.,layer*9.);
        let id=floor(grid);
        let f=hash(id);
        let local=fract(grid)-vec2f(0.5)-0.32*vec2f(sin(52.*f+t),cos(91.*f+2.*t));
        let alpha=0.5+0.5*cos(90.*f + (1.+layer)*t);
        let intensity=exp(-length(local)*(46.+15.*layer)) * alpha;
        color += vec3f(1.,0.72,0.55)*intensity;
    }
    return vec4f(color,1.);
}
