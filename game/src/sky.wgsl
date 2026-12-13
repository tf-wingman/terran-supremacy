#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings::{view, globals}}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> sky: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var earth: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var map_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var nebula: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var nebula_sampler: sampler;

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
    let p = dir.xy + vec2(dir.z*0.28,dir.z*0.52);
    let coords = vec2(0.48,0.52) + vec2(0.474,-0.72)*p;
    let image = textureSampleLevel(nebula,nebula_sampler,clamp(coords,vec2(0.),vec2(1.)),0.).rgb;
    let mist = clouds(p*5.4+vec2(16.,9.));
    let haze = mix(vec3(0.03,0.11,0.25),vec3(0.24,0.055,0.11),mist);
    var color = vec3(0.0009,0.0018,0.004) + haze*(0.01+pow(mist,5.)*0.28);
    let fade = smoothstep(0.,0.17,min(coords.x,1.-coords.x))*smoothstep(0.,0.15,min(coords.y,1.-coords.y));
    color += image*vec3(0.68,0.87,1.)*fade;
    color += star_layer(uv*350.,0.05,0.20,t)*0.52;
    color += star_layer(uv*105.,0.055,0.109,t)*1.4;
    color += star_layer(uv*28.,0.047,0.042,t)*3.1;
    return color;
}

// Log-radius is the material coordinate. As time advances a parcel moves
// towards smaller radii, completing progressively shorter orbits.
fn plasma(r:f32,a:f32,t:f32) -> vec3<f32> {
    let rad=max(r,0.56);
    let scroll = log(rad)+t*0.147;
    let twist = 7.3*log(rad)-t*0.52;
    let spiral = a+twist;
    let flow = vec2(cos(spiral),sin(spiral));
    let eddy = noise(flow*2.2+scroll*4.)-0.5;
    let distance = scroll+0.014*eddy;
    let ribbons = noise(vec2(distance*49.,flow.x*6.+flow.y*3.));
    let wave = noise(vec2(distance*18.,flow.x*2.-flow.y*3.));
    let wisps = noise(vec2(distance*118.,flow.y*9.+flow.x*12.));
    let knots = pow(max(0.,cos(spiral*3.+eddy+0.9*sin(scroll*11.))),12.);
    return vec3(wave*wave,ribbons*wisps,knots);
}

// Many discrete hot particles travel down the disk. Each radial row has
// a different phase and a finite tail, making its direction legible in motion.
fn infall(p:vec2<f32>,time:f32,rows:f32) -> f32 {
    let r=max(length(p),0.03);
    let m=log(r);
    let a=atan2(p.y,p.x)/6.283185;
    let y=(m+0.149*time)*rows;
    let row=floor(y);
    let offset=hash(vec2(row,rows));
    let x=(a+1.12*m-0.086*time)*13.+offset*19.;
    let id=vec2(modulo13(floor(x)),row);
    let intensity=hash(id);
    let dy=abs(fract(y)-0.5);
    let dx=fract(x);
    let trail=exp(-dx*(4.+intensity*6.))*exp(-dy*dy*37.);
    return trail*smoothstep(0.52,1.,intensity)*smoothstep(0.65,1.22,r);
}

fn modulo13(x:f32)->f32 {return x-13.*floor(x/13.);}

fn singularity(q:vec2<f32>, bg:vec3<f32>, white:bool, time:f32) -> vec3<f32> {
    let t=select(time,-time,white);
    let p = mat2x2<f32>(vec2(0.972,-0.234),vec2(0.234,0.972))*q;
    let r = length(p);
    let a = atan2(p.y,p.x);
    let fire = select(vec3(1.,0.48,0.158),vec3(0.23,0.67,1.),white);
    let ember = select(vec3(0.79,0.128,0.034),vec3(0.089,0.18,0.76),white);
    let hot = select(vec3(1.,0.83,0.54),vec3(0.71,0.96,1.),white);
    let edge = r-1.;
    let side = clamp(0.87-0.23*p.x,0.30,1.4);
    let pulse = 0.76+0.18*cos(4.*a-3.8*t)+0.06*sin(9.*a-t*6.);
    let arc = abs(p.y)/max(0.001,r);
    let core=select(vec3(0.00004,0.00006,0.00012),hot*(0.35+1.7*pow(max(0.,1.-r),0.5)+0.32*pulse),white);
    var c = mix(core,bg,smoothstep(-0.005,0.02,edge));
    // Lensing folds the back of the flow into an arc above and below the shadow.
    let bent = r-arc*select(0.04,0.13,p.y>0.);
    let bands = plasma(bent,a,t*2.5);
    let crest = exp(-abs(bent-1.01)*10.);
    let flux = 0.17+2.2*bands.x+2.*bands.y+bands.z;
    c += (fire*flux*crest*side+ember*0.14*exp(-1.82*edge))*smoothstep(-0.018,0.08,edge);
    c += hot*exp(-abs(edge)*138.)*(2.5+2.4*pulse);
    c += fire*exp(-abs(edge)*23.)*pulse*0.7;
    let funnel=plasma(0.87+r*0.24,a,t*1.8);
    c+=ember*pow(max(0.,funnel.x+funnel.y-0.42),2.)*exp(-abs(edge)*3.)*smoothstep(-0.06,0.14,edge);
    // Foreground disk crosses the lower shadow. Turbulence rides inward with the gas.
    let z = (p.y+0.145*exp(-0.19*p.x*p.x))*4.65;
    let plane = vec2(p.x,z);
    let radius = length(plane);
    let phase = atan2(z,p.x);
    let gas = plasma(radius,phase,t);
    let turbulence = gas.x+gas.y*0.86+gas.z*0.35;
    let heat = side*(0.09+2.25*turbulence*turbulence);
    let near = smoothstep(0.93,1.38,radius);
    let falloff = exp(-max(0.,radius-1.25)*0.61)*near;
    let front = max(smoothstep(0.96,1.03,r),1.-smoothstep(-0.08,0.02,z));
    let density=falloff*front;
    let light = mix(ember,fire,clamp(0.93-0.155*radius+gas.y,0.,1.));
    c += light*heat*density*1.44;
    c += hot*gas.z*gas.y*density*2.5;
    c += hot*infall(plane,t,29.)*density*14.;
    c += fire*infall(vec2(p.x,p.y*2.48),t,58.)*exp(-0.34*radius)*smoothstep(0.98,1.09,r)*6.;
    c += ember*exp(-abs(z)*0.95)*exp(-abs(p.x)*0.49)*0.12;
    c += hot*exp(-abs(z+0.11)*31.-abs(p.x)*0.76)*smoothstep(0.91,1.12,r)*pulse;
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
