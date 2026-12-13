#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings::{view, globals}}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> sky: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var earth: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var map_sampler: sampler;

fn hash(p: vec2<f32>) -> f32 {
    var k = fract(p.xyx * vec3(0.1031,0.1030,0.0973));
    k += dot(k,k.yzx+33.33);
    return fract((k.x+k.y)*k.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let t = f*f*(3.-2.*f);
    return mix(mix(hash(cell),hash(cell+vec2(1.,0.)),t.x),
               mix(hash(cell+vec2(0.,1.)),hash(cell+vec2(1.)),t.x),t.y);
}

fn clouds(q: vec2<f32>) -> f32 {
    var p = q;
    var v = 0.;
    var amplitude = 0.52;
    for(var i=0; i<6; i++) {
        v += amplitude * noise(p);
        p = mat2x2<f32>(vec2(1.73,1.21),vec2(-1.21,1.73))*p+8.21;
        amplitude *= 0.5;
    }
    return v;
}

fn star_layer(p: vec2<f32>, probability: f32, size: f32, t:f32) -> vec3<f32> {
    let cell = floor(p);
    let strength = hash(cell);
    let delta = fract(p)-0.15-0.7*vec2(hash(cell+19.7),hash(cell-53.1));
    let d2 = dot(delta,delta) / (size*size);
    let sparkle = exp(-d2*1.65)+0.056*exp(-d2*0.097);
    let intensity = smoothstep(1.-probability,1.,strength);
    let hue = mix(vec3(0.39,0.68,1.),vec3(1.,0.79,0.59),hash(cell+14.35));
    return hue*sparkle*intensity*(0.88+0.12*sin(t*1.7+cell.x));
}

fn deep_space(dir: vec3<f32>, t:f32) -> vec3<f32> {
    let uv = vec2(atan2(dir.x,-dir.z),asin(clamp(dir.y,-1.,1.)));
    let p = vec2(dir.x+0.32*dir.z,dir.y-0.41*dir.z);
    let mist = clouds(p*4.8+vec2(15.,10.));
    let dust = clouds(p*14.+mist*2.9);
    let arm = abs(p.y-0.48*p.x-0.20+(mist-0.5)*0.62);
    let band = exp(-arm*5.6);
    let nebulosity = pow(max(0.,mist+0.45*dust-0.38),2.7);
    let pigment = mix(vec3(0.035,0.22,0.43),vec3(0.17,0.048,0.29),smoothstep(0.34,0.72,dust));
    var color = vec3(0.0017,0.0041,0.012)+pigment*(0.07+band)*nebulosity;
    color += vec3(0.001,0.006,0.012)*mist;
    color += star_layer(uv*430.,0.10,0.22,t)*(0.55+band);
    color += star_layer(uv*133.,0.068,0.106,t)*1.6;
    color += star_layer(uv*34.,0.053,0.041,t)*4.3;
    return color;
}

// A lensed pair of arcs behind an inclined, turbulent accretion disk.
fn singularity(q:vec2<f32>, bg:vec3<f32>, white:bool, t:f32) -> vec3<f32> {
    let p = mat2x2<f32>(vec2(0.978,-0.208),vec2(0.208,0.978))*q;
    let r = length(p);
    let core = select(vec3(0.00008,0.00008,0.00016),vec3(3.1,5.7,8.5),white);
    let ember = select(vec3(1.,0.235,0.052),vec3(0.15,0.41,1.),white);
    let fire = select(vec3(1.,0.62,0.29),vec3(0.47,0.79,1.),white);
    let edge = abs(r-1.);
    let angle = atan2(p.y,p.x);
    let arch = pow(abs(p.y)/(r+0.0001),0.8);
    let warp = r-1.-arch*select(0.028,0.1,p.y>0.);
    let rays = clouds(vec2(warp*33.,angle*2.+t*0.027));
    let side = clamp(0.77-0.27*p.x,0.28,1.4);
    var c = mix(core,bg,smoothstep(0.995,1.012,r));
    c += fire*exp(-edge*138.)*3.4;
    c += ember*exp(-edge*14.)*0.34;
    c += fire*exp(-abs(warp)*14.)*rays*side*1.12;
    c += ember*exp(-max(r-1.,0.)*1.35)*smoothstep(0.94,1.12,r)*0.13;
    let y = p.y+0.068*exp(-p.x*p.x*0.24);
    let z = y*9.8;
    let radius = length(vec2(p.x,z));
    let a = atan2(z,p.x);
    let layer = clouds(vec2(9.*radius+0.22*a,a*2.-0.06*t));
    let filaments = noise(vec2(radius*87.,a*4.+t*0.11));
    let heat = (0.32+layer*layer*2.2+filaments*0.24)*side;
    let density = smoothstep(1.05,1.47,radius)*exp(-max(0.,radius-1.45)*0.61);
    let front = max(smoothstep(0.98,1.025,r),1.-smoothstep(-0.09,0.025,y));
    let light = mix(ember,fire,clamp(heat*1.26-0.155*radius,0.,1.));
    c += light*heat*density*front*1.9;
    c += fire*exp(-abs(y)*60.)*exp(-abs(p.x)*0.5)*smoothstep(0.85,1.15,r)*2.;
    c += ember*exp(-abs(y)*5.)*exp(-abs(p.x)*0.64)*0.19;
    return c;
}

fn planet(p:vec2<f32>, bg:vec3<f32>, t:f32) -> vec3<f32> {
    let r=length(p);
    let n=vec3(p,sqrt(max(0.,1.-r*r)));
    let sun=normalize(vec3(-0.9,0.56,0.11));
    let light=max(0.,dot(n,sun));
    let uv=vec2(fract(0.59+atan2(n.x,n.z)/6.283+t*0.0006),0.5-asin(clamp(n.y,-1.,1.))/3.14159);
    let terrain=textureSampleLevel(earth,map_sampler,uv,0.).rgb;
    let mist=clouds(uv*vec2(97.,62.)+clouds(uv*13.)*4.);
    let base=mix(terrain,vec3(0.95),smoothstep(0.48,0.8,mist));
    let atmosphere=vec3(0.073,0.43,1.)*(0.17+1.3*light);
    let day=base*(0.026+light*1.8)+vec3(0.002,0.007,0.02)+atmosphere*pow(r,7.);
    return mix(day,bg,smoothstep(0.997,1.002,r))+atmosphere*(0.36*exp(-abs(r-1.)*23.)+1.2*exp(-abs(r-1.)*180.));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir=normalize(in.world_position.xyz-view.world_position);
    let t=globals.time;
    let bg=deep_space(dir,t);
    let axis=normalize(vec3(0.346,-0.14,-1.));
    let horizontal=normalize(cross(axis,vec3(0.,1.,0.)));
    let vertical=cross(horizontal,axis);
    let facing=dot(axis,dir);
    let pos=vec2(dot(dir,horizontal),dot(dir,vertical))/max(0.01,facing);
    var c=bg;
    if facing>0.42 {
        if sky.x<1.5 {
            c=singularity(pos/0.124,bg,sky.x>0.5,t);
        } else if sky.x<2.5 {
            let p=pos/0.056;
            let beam=abs(p.x+0.41*p.y);
            let r=length(p);
            let jets=exp(-beam*4.5)*exp(-r*0.22)*(1.+0.4*sin(2.4*r-t*2.));
            let pulse=0.84+0.16*sin(t*2.6);
            c+=vec3(0.11,0.33,1.)*(jets*4.+exp(-r*0.79)*2.)*pulse;
            c+=vec3(0.52,0.94,1.)*(3.5*exp(-beam*25.-r*0.26)+exp(-abs(p.y)*40.-r*0.72));
            c+=vec3(6.)*(1.-smoothstep(0.77,1.04,r));
        } else if sky.x<3.5 {
            c=planet((pos-vec2(0.069,0.075))/0.385,bg,t);
        } else {
            let p=pos/0.167;
            let r=length(p);
            let a=atan2(p.y,p.x);
            let flame=clouds(vec2(a*14.+0.13*t,r*6.-0.43*t));
            let surface=clouds(p*22.+0.05*t);
            let temp=(0.21+flame)*exp(-max(0.,r-1.)*7.);
            c+=vec3(1.,0.23,0.018)*exp(-r*1.42)*1.4;
            c+=vec3(1.,0.32,0.046)*temp*temp*3.;
            c+=vec3(1.,0.58,0.19)*(1.-smoothstep(0.994,1.003,r))*(0.12+surface*2.);
        }
        c=mix(bg,c,smoothstep(0.42,0.7,facing));
    }
    return vec4(max(c,vec3(0.)),1.);
}
