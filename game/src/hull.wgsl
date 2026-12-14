#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings::{view, globals, lights}, shadows}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> tint: vec4<f32>;

fn random(p:vec2<f32>)->f32 {
    let v=fract(p.xyx*vec3(0.1143,0.133,0.125));
    let h=v+dot(v,v.zxy+72.54);
    return fract((h.x+h.z)*h.y);
}

// Analytic widths keep the cell interconnects from scintillating in orbit.
fn conductor(p:vec2<f32>, footprint:vec2<f32>, width:vec2<f32>)->f32 {
    let d=abs(fract(p+0.5)-0.5);
    let wire=1.-smoothstep(width-0.5*footprint,width+0.5*footprint,d);
    let filtered=mix(wire,2.*width,smoothstep(vec2(0.21),vec2(0.83),footprint));
    return max(filtered.x,filtered.y);
}

fn cells(pos:vec2<f32>, footprint:vec2<f32>, grazing:f32)->vec3<f32> {
    let q=pos*vec2(32.,48.);
    let fw=max(footprint*vec2(32.,48.),vec2(0.001));
    let resolved=1.-smoothstep(0.26,0.85,max(fw.x,fw.y));
    let wafer=fract(q)-0.5;
    let corners=smoothstep(0.87,0.945,abs(wafer.x)+abs(wafer.y))*resolved;
    let variation=(random(floor(q))-0.5)*resolved;
    let film=mix(vec3(0.008,0.031,0.092),vec3(0.029,0.051,0.184),0.58+variation+grazing);
    let isolation=conductor(q,fw,vec2(0.015,0.019));
    let bus=conductor(q/vec2(5.,6.),fw/vec2(5.,6.),vec2(0.013,0.01));
    let contact=conductor(q*vec2(3.,1.),fw*vec2(3.,1.),vec2(0.014,0.012));
    let silicon=mix(film,vec3(0.26,0.37,0.5),0.24*contact);
    return mix(mix(silicon,vec3(0.23,0.15,0.059),max(isolation,corners)),vec3(0.4,0.47,0.54),bus);
}

// Faceted, creased thermal film. Use surface-space coordinates so folds
// stay attached to a rotating part, fading out before they alias.
fn wrinkle(p:vec2<f32>)->f32 {
    let a=floor(p);
    let f=fract(p);
    let u=mix(random(a),random(a+vec2(1.,0.)),f.x);
    let w=mix(random(a+vec2(0.,1.)),random(a+1.),f.x);
    return abs(mix(u,w,f.y)*2.-1.);
}

fn film(pos:vec2<f32>,fw:vec2<f32>)->f32 {
    let p=pos*vec2(15.,8.);
    let broad=wrinkle(p);
    let fine=wrinkle(vec2(p.x+p.y,p.x-p.y)*1.73+3.*broad);
    let detail=1.-smoothstep(0.008,0.056,max(fw.x,fw.y));
    return mix(0.44,0.46*broad+0.38*fine+0.16*wrinkle(p*5.),detail);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let n=normalize(in.world_normal);
    let v=normalize(view.world_position-in.world_position.xyz);
    let sun=normalize(lights.directional_lights[0].direction_to_light);
    let pos=in.uv;
    let footprint=max(fwidth(pos),vec2(0.00001));
    let paint=in.color.rgb;
    let finish=in.color.a;
    let t=globals.time;

    let shadow=shadows::fetch_directional_shadow(0u,in.world_position,n,(view.view_from_world*in.world_position).z);
    let direct=max(0.,dot(n,sun))*shadow;
    let reflection=reflect(-v,n);
    let fresnel=pow(1.-clamp(dot(n,v),0.,1.),4.);
    // Hard sunlight, blue orbital bounce and a narrower reflection off metal.
    let sky=normalize(vec3(-0.65,0.33,-0.69));
    let bounce=0.5+0.5*dot(n,sky);
    let indirect=vec3(0.041,0.055,0.094)+vec3(0.147,0.216,0.314)*bounce*bounce;
    let light=indirect+direct*vec3(1.84,1.61,1.34);
    let highlight=clamp(dot(reflection,sun),0.,1.);
    let reflected_sun=vec3(5.,4.65,4.1)*pow(highlight,89.)*shadow;
    let distant=vec3(0.27,0.45,0.81)*pow(max(0.,dot(reflection,sky)),12.);
    let rim=fresnel*vec3(0.13,0.18,0.27);
    let glint=reflected_sun+distant+rim;
    var lit=paint*light+glint*0.085;

    if finish>0. {
        var power=finish;
        if paint.r>0.9 && paint.g<0.09 {
            power*=0.047+1.4*pow(max(0.,sin(t*3.5+floor(pos.x))),20.);
        }
        lit=paint*power;
    } else if finish< -7.5 {
        let satin=pow(highlight,18.)*shadow;
        lit=paint*(light*0.69+0.84*satin+glint*1.46)+rim*0.36;
    } else if finish< -6.5 {
        let stitch=conductor(vec2(pos.x+pos.y,pos.x-pos.y)*4.4,footprint*6.,vec2(0.017));
        lit=paint*light*(0.96-0.21*stitch)+glint*0.055;
    } else if finish< -5.5 {
        let folds=film(pos,footprint);
        let flare=pow(max(0.,1.-abs(folds-0.4+0.16*highlight)),18.);
        let sheen=(0.1+flare*1.18)*(0.1+direct);
        lit=paint*(light*(0.29+folds)+glint+sheen)+vec3(1.,0.72,0.3)*sheen*0.23;
    } else if finish< -4.5 {
        let circuit=conductor(pos*vec2(6.4,8.),footprint*vec2(6.4,8.),vec2(0.022));
        // Amber substrate shows through the gaps behind the dark cell strings.
        let through=max(0.,-dot(n,sun));
        let gaps=conductor(pos*vec2(32.,48.),footprint*vec2(32.,48.),vec2(0.024,0.029));
        let transmitted=paint*through*(0.16+1.08*gaps);
        lit=mix(paint*light+transmitted,vec3(0.026,0.019,0.027)*light,circuit)+glint*0.19;
    } else if finish< -3.5 {
        let lines=conductor(pos*vec2(3.1,29.),footprint*vec2(3.1,29.),vec2(0.015,0.034));
        lit=paint*(light+0.125)*(1.-0.39*lines)+glint*0.14;
    } else if finish< -2.5 {
        let phase=fract(pos.y*0.18-t*0.68);
        lit=paint*(0.22+4.*pow(phase,10.))+vec3(1.5)*pow(phase,38.);
    } else if finish< -1.5 {
        let cell=cells(pos,footprint,fresnel);
        lit=cell*(0.26+light*vec3(0.41,0.68,1.18))+glint*0.12+rim;
    } else if finish< -0.5 {
        lit=paint*(0.47+0.32*light)+glint+vec3(0.055,0.133,0.184)*pow(bounce,4.);
    }
#ifdef WEBGL2
    // The fallback uses an LDR target. Roll off the shoulder here so small
    // highlights do not burn through the wires and cell gaps before FXAA.
    lit=lit/(1.+lit*0.82);
#endif
    let scan=0.52+0.23*sin(15.*in.world_position.y-t*3.);
    return vec4(mix(lit,tint.rgb*(scan+fresnel+direct),tint.a),1.);
}
