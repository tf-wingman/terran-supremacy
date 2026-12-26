#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings::{view, globals, lights}}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> sky: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var earth: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var map_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var nebula: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var nebula_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var weather_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var weather_sampler: sampler;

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

// Orbital view. Distances in Earth radii. A ray from the station intersects
// the cloud shell before the surface. The apparent limb follows the same
// tangent as the near root of the ray/sphere intersection.
fn ground_uv(n:vec3<f32>,t:f32)->vec2<f32> {
    return vec2(fract(0.848+atan2(n.x,n.y)/6.283185+t*0.00019),
                0.5-asin(clamp(-n.z,-1.,1.))/3.141593);
}

fn orbit(dir:vec3<f32>, sun:vec3<f32>, bg:vec3<f32>, t:f32)->vec3<f32> {
    let distance=1.+420./6371.;
    let observer=vec3(0.,distance,0.);
    let center=-distance*dir.y;
    let tangent=sqrt(distance*distance-1.);
    let h=center-tangent;
    let limb=vec3(0.098,0.48,1.52);
    let glow=limb*(exp(-abs(h)*62.)*0.29+exp(-abs(h)*286.)*0.93);
    if h<0. { return bg+glow; }
    let square=center*center+1.-distance*distance;
    let sea=observer+dir*(center-sqrt(max(0.,square)));
    let high=normalize(observer+dir*(center-sqrt(max(0.,square+0.00314))));
    let uv=ground_uv(sea,t);
    let high_uv=ground_uv(high,t);
    let facing=clamp(dot(-dir,sea),0.,1.);
    let daylight=max(0.,dot(sea,sun));
    let land=textureSampleLevel(earth,map_sampler,uv,0.).rgb;
    let ocean=smoothstep(0.024,0.107,land.b-land.g);
    let specular=pow(max(0.,dot(reflect(dir,sea),sun)),115.)*ocean;
    let terrain=mix(land*0.65,vec3(0.007,0.046,0.123),ocean)+vec3(0.85,0.72,0.62)*specular;
    // Satellite cloud patterns set the large-scale weather. Smaller
    // turbulent filaments and a displaced shadow travel with that layer.
    let wind=high_uv+vec2(-0.000011*t,0.);
    let scale=vec2(598.,321.);
    let weather=clouds(wind*scale);
    let strand=clouds((wind+weather*0.001)*scale*3.65);
    let q=wind+vec2(weather-0.5,strand-0.5)*0.0013;
    let field=textureSampleLevel(weather_map,weather_sampler,q,0.).r;
    let cloud=clamp((sqrt(field)*0.89+weather*0.44+strand*0.4-0.489),0.,1.);
    let shadow=textureSampleLevel(weather_map,weather_sampler,q+vec2(-0.00043,0.00081),0.).r;
    let floor_color=terrain*(1.-shadow*0.52)+vec3(0.01,0.024,0.056)*weather;
    let albedo=mix(floor_color,vec3(0.7,0.77,0.89),cloud*cloud*(1.16+0.23*strand));
    let haze=0.48*exp(-facing*5.6)+0.131;
    let blue=vec3(0.108,0.352,0.806)*haze;
    return (albedo*(1.-haze)+blue)*(daylight*0.79+0.26)+glow;
}

// Filtered view of a photosphere. The projected disk, shadows, solar
// blankets and radiator pointing all use the same directional light.
fn photosphere(ray:vec3<f32>,axis:vec3<f32>,bg:vec3<f32>,t:f32)->vec3<f32> {
    let along=dot(axis,ray);
    if along<0.59 {return bg;}
    let tangent=normalize(cross(axis,vec3(0.,1.,0.)));
    let p=vec2(dot(tangent,ray),dot(cross(tangent,axis),ray))/(0.115*along);
    let r=length(p);
    let outwards=p/max(0.001,r);
    let band=clouds(6.*outwards+vec2(0.,t*0.058));
    let plume=clouds(outwards*25.+outwards*(r*4.-t*0.48)+band*2.4);
    let above=max(0.,r-1.);
    let corona=(0.26+1.64*plume*plume)*exp(-above*(5.9-4.2*band));
    let limb=exp(-abs(r-1.)*30.);
    var light=bg+vec3(1.,0.31,0.058)*(0.3*exp(-above*1.72)+corona+limb*0.9);
    if r<1.02 {
        let mu=sqrt(max(0.,1.-r*r));
        let surface=p+vec2(t*0.012*mu,0.);
        let activity=clouds(surface*7.4+mu*0.78);
        let granules=clouds(surface*89.+activity*3.);
        let spots=1.-smoothstep(0.789,0.869,activity+0.052*granules)*0.7;
        let intensity=(0.4+0.6*mu)*(0.788+0.47*granules)*spots;
        let disk=vec3(4.2,2.22,0.63)*intensity*intensity+vec3(0.56,0.142,0.05);
        light=mix(disk,light,smoothstep(0.994,1.004,r));
    }
    return light;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let ray=normalize(in.world_position.xyz-view.world_position);
    let c_yaw=cos(sky.y);
    let s_yaw=sin(sky.y);
    let dir=vec3(c_yaw*ray.x-s_yaw*ray.z,ray.y,s_yaw*ray.x+c_yaw*ray.z);
    let t=globals.time;
    let bg=deep_space(dir,t);
    if sky.x>3.5 {
        return vec4(photosphere(ray,normalize(lights.directional_lights[0].direction_to_light),bg*0.46,t),1.);
    }
    if sky.x>2.5 {
        let light=lights.directional_lights[0].direction_to_light;
        let sun=vec3(c_yaw*light.x-s_yaw*light.z,light.y,s_yaw*light.x+c_yaw*light.z);
        return vec4(orbit(dir,sun,bg*0.18,t),1.);
    }
    let axis=normalize(vec3(0.355,-0.305,-1.));
    let horizontal=normalize(cross(axis,vec3(0.,1.,0.)));
    let vertical=cross(horizontal,axis);
    let facing=dot(axis,dir);
    let pos=vec2(dot(dir,horizontal),dot(dir,vertical))/max(0.01,facing);
    var c=bg;
    if facing>0.42 {
        if sky.x<1.5 {
            c=singularity(pos/0.072,bg,sky.x>0.5,t);
        } else {
            let p=pos/0.056;
            let beam=abs(p.x+0.41*p.y);
            let r=length(p);
            let jets=exp(-beam*4.5)*exp(-r*0.22)*(1.+0.4*sin(2.4*r-t*2.));
            let pulse=0.84+0.16*sin(t*2.6);
            c+=vec3(0.11,0.33,1.)*(jets*4.+exp(-r*0.79)*2.)*pulse;
            c+=vec3(0.52,0.94,1.)*(3.5*exp(-beam*25.-r*0.26)+exp(-abs(p.y)*40.-r*0.72));
            c+=vec3(6.)*(1.-smoothstep(0.77,1.04,r));
        }
        c=mix(bg,c,smoothstep(0.42,0.7,facing));
    }
    return vec4(max(c,vec3(0.)),1.);
}
