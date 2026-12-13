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
    let p = vec2(dir.x,dir.y-dir.z*0.54);
    let coords = vec2(0.47,0.43) + vec2(0.65,-1.03)*p;
    let image = textureSampleLevel(nebula,nebula_sampler,clamp(coords,vec2(0.),vec2(1.)),0.).rgb;
    let mist = clouds(p*5.4+vec2(16.,9.));
    let haze = mix(vec3(0.03,0.11,0.25),vec3(0.24,0.055,0.11),mist);
    var color = vec3(0.0009,0.0018,0.004) + haze*(0.01+pow(mist,5.)*0.28);
    let fade = smoothstep(0.,0.17,min(coords.x,1.-coords.x))*smoothstep(0.,0.15,min(coords.y,1.-coords.y));
    color += image*vec3(0.57,0.94,1.19)*fade;
    color += star_layer(uv*340.,0.031,0.205,t)*0.52;
    color += star_layer(uv*105.,0.024,0.099,t)*1.4;
    color += star_layer(uv*28.,0.032,0.04,t)*3.1;
    return color;
}

// Trace null geodesics in the camera-ray plane, using inverse Schwarzschild
// radius u and polar angle theta. u'' = 1.5 u^2 - u, with critical impact
// parameter 3 sqrt(3) / 2. The same rotating gas is visible in every image.
fn singularity(q:vec2<f32>, bg:vec3<f32>, white:bool, time:f32) -> vec3<f32> {
    let t=select(time,-time,white);
    let p=mat2x2<f32>(vec2(0.998,-0.055),vec2(0.055,0.998))*q;
    let radius=max(length(p),0.0001);
    let direction=p/radius;
    let b=2.5980762*radius;
    let inc=0.088;
    let rise=direction.y*sqrt(1.-inc*inc);
    let side=clamp(1.0-0.12*p.x,0.50,1.75);
    let ember=select(vec3(0.80,0.034,0.001),vec3(0.038,0.095,0.91),white);
    let warm=select(vec3(1.,0.235,0.028),vec3(0.1,0.66,1.),white);
    let hot=select(vec3(1.,0.53,0.143),vec3(0.55,0.96,1.),white);
    let inner=select(vec3(0.00004),vec3(2.0,4.5,8.),white);
    let photon=abs(radius-1.);
    var light=vec3(0.);
    var transparency=1.;
    var u=0.;
    var du=1./b;
    var theta=0.;
    var cos_phi=1.;
    var sin_phi=0.;
    // Integrate with a leapfrog step. Stratification avoids contouring at
    // grazing angles while keeping opacity stable across viewing distances.
    let step=0.038;
    let near_step=step*clamp(0.096*b,0.00001,1.);
    let cs0=cos(near_step); let sn0=sin(near_step);
    let cs=cos(step);
    let sn=sin(step);
    let height=0.017;
    for(var i=0;i<192;i++){
        let near=theta<0.5 && u<0.48;
        let dt=select(step,near_step,near);
        let cphi=select(cs,cs0,near); let sphi=select(sn,sn0,near);
        let next_u=u+du*dt;
        let next_cos=cos_phi*cphi-sin_phi*sphi;
        let next_sin=sin_phi*cphi+cos_phi*sphi;
        let h0=cos_phi*inc+rise*sin_phi;
        let h1=next_cos*inc+rise*next_sin;
        if min(abs(h0),abs(h1))<0.088 || h0*h1<0. {
            // Closest point on this step to the equatorial gas layer.
            let k=mix(0.5,clamp(h0/(h0-h1+0.0000001),0.02,0.98),smoothstep(0.002,0.021,abs(h1-h0)));
            let scale=mix(u,next_u,k);
            if scale>0.051 && scale<0.435 {
                let rad=1./scale;
                let x=mix(sin_phi,next_sin,k)*direction.x;
                let z=mix(cos_phi,next_cos,k);
                let phase=atan2(z,x);
                let lr=log(rad);
                let spin=phase+lr*6.9-0.51*t;
                let flow=vec2(cos(spin),sin(spin));
                let drift=lr+t*0.119;
                let plume=noise(flow*2.54+drift*4.);
                let swirl=noise(flow*8.4+drift*12.);
                let h=0.5*(h0+h1)+0.013*(swirl-0.5)+0.014*(plume-0.5);
                let sigma=height+abs(h0-h1)*0.43;
                let thickness=exp(-h*h/(sigma*sigma));
                let lane=drift+0.019*plume+0.009*swirl;
                let eddies=noise(vec2(lane*28.,flow.x*2.1+flow.y*3.7));
                let streak=noise(vec2(lane*71.,flow.y*4.3+flow.x*2.));
                let gas=0.14+0.87*eddies+0.52*streak+0.37*plume;
                let cut=smoothstep(2.58,3.1,rad)*(1.-smoothstep(10.,18.,rad));
                let surge=pow(max(0.,sin(spin*3.+plume*3.2+swirl*1.45)),9.);
                let power=cut*side*pow(3.6/rad,1.59)*gas*gas*(1.12+surge*1.41);
                let tint=mix(ember,warm,smoothstep(0.16,1.51,power));
                let heat=mix(tint,hot,smoothstep(1.08,3.2,power));
                let opacity=thickness*cut*(0.12+0.43*gas)*min(1.,rad*0.17)*min(1.,dt*rad/b*7.);
                light+=transparency*heat*power*opacity*3.25;
                transparency*=exp(-opacity*1.46);
            }
        }
        u=next_u;
        cos_phi=next_cos;
        sin_phi=next_sin;
        du+=dt*(1.5*u*u-u);
        theta+=dt;
        if u>1. || u<0. || transparency<0.018 { break; }
    }
    let edge=1.0+0.45*sin(atan2(p.y,p.x)*4.-t*3.4);
    let ring=hot*(exp(-photon*210.)*edge+0.045*exp(-photon*24.));
    let under=mix(inner,bg*smoothstep(1.,3.,radius),smoothstep(0.998,1.006,radius));
    return light + transparency*(under+ring) + ember*exp(-max(radius-1.,0.)*1.6)*0.023*smoothstep(1.,1.31,radius);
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
    let ray=normalize(in.world_position.xyz-view.world_position);
    let c_yaw=cos(sky.y);
    let s_yaw=sin(sky.y);
    let dir=vec3(c_yaw*ray.x-s_yaw*ray.z,ray.y,s_yaw*ray.x+c_yaw*ray.z);
    let t=globals.time;
    let bg=deep_space(dir,t);
    let axis=normalize(vec3(0.355,-0.305,-1.));
    let horizontal=normalize(cross(axis,vec3(0.,1.,0.)));
    let vertical=cross(horizontal,axis);
    let facing=dot(axis,dir);
    let pos=vec2(dot(dir,horizontal),dot(dir,vertical))/max(0.01,facing);
    var c=bg;
    if facing>0.42 {
        if sky.x<1.5 {
            c=singularity(pos/0.072,bg,sky.x>0.5,t);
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
