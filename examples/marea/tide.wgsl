// A 4:5 screen print. Grain stays locked to the paper while the waves move.
fn hash(p:vec2f)->f32{
    var q=fract(p.xyx*vec3f(.1031,.11369,.13787));
    q+=dot(q,q.yzx+19.19);
    return fract((q.x+q.y)*q.z);
}

fn shade(uv:vec2f)->vec4f{
    let seed=frame.controls.x;
    let grain=frame.controls.y;
    let time=frame.time;
    let amplitude=frame.pointer.x;
    let density=frame.pointer.y;
    let palette=i32(frame.scale)-1;
    var paper=vec3f(.981,.95,.864);
    var sun=vec3f(1.,.286,.125);
    var ink=vec3f(.024,.110,.304);
    var bright=vec3f(.056,.303,.925);
    var foam=vec3f(.75,.91,.99);
    if palette==1{
        sun=vec3f(1.,.63,.04);ink=vec3f(.252,.060,.11);
        bright=vec3f(.87,.19,.083);foam=vec3f(1.,.81,.58);
    }
    if palette==2{
        sun=vec3f(.96,.418,.29);ink=vec3f(.018,.177,.146);
        bright=vec3f(.016,.58,.456);foam=vec3f(.75,.94,.65);
    }
    let pixel=uv*frame.resolution;
    let speck=hash(floor(pixel))-.5;
    let coarse=hash(floor(pixel/2.))-.5;
    let q=uv+vec2f(speck,coarse)*grain*.003;
    let x=q.x;
    let y=q.y;
    let disk=length((q-vec2f(.699+.07*sin(seed*3.4),.343+.029*sin(seed*2.1)))*vec2f(1.,1.25));
    var col=mix(paper,mix(sun,sun*vec3f(1.,.71,.46),smoothstep(.2,.55,y)),1.-smoothstep(.192,.1935,disk));
    // Flowing bands. Each contour interpolates two independently moving ridges.
    let a=.034+.105*amplitude;
    let t=time*.44+seed*2.29;
    for(var n=0;n<7;n++){
        let i=f32(n);
        let b=t+i*1.6;
        let crest=.412+i*.091+a*(.69*sin(x*5.7+b)+.32*sin(x*10.4-b*.8)+.11*sin(20.*x+b));
        if y>crest {
            let f=(y-crest)/(.185+.055*cos(x*5.+b));
            let tone=mix(bright,ink,clamp(.175*i+.29*f,0.,1.));
            let tint=select(tone,mix(tone,foam,.48),n==0);
            let stripe=f*(7.+density*24.);
            let d=abs(fract(stripe)-.5);
            let aa=max(.015,abs(7.+density*24.)/(frame.resolution.y*.3));
            let line=1.-smoothstep(.055-aa,.055+aa,d);
            let fade=(.38+.3*cos(i*2.+x*5.+t*.4))*exp(-1.8*f);
            col=mix(tint,foam,line*fade);
            col=mix(paper,col,smoothstep(0.,.002,y-crest));
        }
    }
    // Slightly porous ink and paper tooth.
    let fleck=select(0.,.24,speck>.484 && coarse>.23);
    return vec4f(col+grain*(speck*.22+coarse*.115+fleck),1.);
}
