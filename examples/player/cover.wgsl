// A procedural record sleeve, independent of the audio source.
fn shade(uv:vec2f)->vec4f {
    let p=uv-0.5;
    let t=frame.time;
    var color=mix(vec3f(.16,.09,.32),vec3f(.99,.48,.33),uv.y);
    let r=length(p-vec2f(0.09,-.08));
    let rings=smoothstep(0.35,0.37,r)-smoothstep(.4,.42,r);
    color+=rings*.08;
    let sun=mix(vec3f(1.,.97,.70),vec3f(1.,.49,.26),uv.y);
    color=mix(color,sun,1.-smoothstep(.265,.267,r));
    for(var i=0;i<46;i++){
        let n=f32(i)/45.;
        let wave=.40+n*.75+.092*cos(7.*uv.x+5.*n+t*.5)+.038*sin(12.*uv.x-7.*n-t*.41);
        let ink=mix(vec3f(.64,.21,.45),vec3f(.075,.065,.21),sqrt(n));
        color=mix(color,ink,smoothstep(wave,wave+.002,uv.y));
        color+=vec3f(.32,.16,.15)*(1.-smoothstep(.0007,.0035,abs(uv.y-wave)));
    }
    return vec4f(color,1.);
}
