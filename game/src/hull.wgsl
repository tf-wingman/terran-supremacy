#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings::{view, globals}, shadows}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> tint: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var plates: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var panel_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var hardware: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var tech_sampler: sampler;

fn random(p:vec2<f32>)->f32 {
    let v=fract(p.xyx*vec3(0.1143,0.133,0.125));
    let h=v+dot(v,v.zxy+72.54);
    return fract((h.x+h.z)*h.y);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let v = normalize(view.world_position-in.world_position.xyz);
    let sun = normalize(vec3(0.84,0.79,-0.36));
    let t=globals.time;
    let pos=in.uv;
    let uv=fract(pos*0.392+0.502);
    let plate=textureSampleLevel(plates,panel_sampler,uv,0.).rgb;
    let tech=textureSampleLevel(hardware,tech_sampler,fract(pos*0.51+0.73),0.).rgb;
    let paint=in.color.rgb;
    let finish=in.color.a;
    let shadow=shadows::fetch_directional_shadow(0u,in.world_position,n,(view.view_from_world*in.world_position).z);
    let key = max(0.,dot(n,sun))*shadow;
    let reflected=reflect(-v,n);
    let grazing=pow(1.-clamp(dot(n,v),0.,1.),4.);
    let sky_fill=max(0.,dot(n,normalize(vec3(-0.35,0.28,0.94))));
    let bounce=max(0.,-n.y);
    let ambient=vec3(0.064,0.077,0.115)+vec3(0.24,0.32,0.53)*sky_fill+vec3(0.069,0.14,0.32)*bounce;
    let light=ambient+key*vec3(2.8,2.83,2.92);
    let highlight=pow(max(0.,dot(reflected,sun)),85.)*shadow;
    let cobalt=pow(max(0.,dot(reflected,normalize(vec3(-0.8,0.2,-0.4)))),12.);
    let machined=paint.r<0.21 && paint.b<0.31;
    let glint=vec3(5.)*highlight+vec3(0.1,0.27,0.76)*cobalt+grazing*vec3(0.25,0.41,0.66);
    let ceramic=paint*(plate.g*0.57+0.61);
    let metal=paint*(tech.g*6.+0.57);
    let alloy=select(ceramic,metal,machined);
    var lit=alloy*light + glint*(0.44+plate.g)*select(0.68,1.,machined);
    let window=vec3(0.65,0.82,1.);
    if machined {lit+=max(0.,tech.g-0.33)*tech.g*vec3(0.23,0.36,0.81);}
    if finish>0. {
        var power=finish;
        if paint.r>0.9 && paint.g<0.09 {
            power*=0.035+1.4*pow(max(0.,sin(t*3.5+floor(pos.x))),18.);
        }
        lit=paint*power;
    } else if finish< -2.5 {
        let phase=fract(pos.y*0.18-t*0.68);
        let pulse=pow(phase,10.);
        lit=paint*(1.5+6.*pulse)+vec3(1.8)*pow(phase,38.);
    } else if finish< -0.5 && finish> -1.5 {
        // Occupied cabin walls, with persistent and switching lights.
        let q=pos*vec2(16.,21.);
        let cell=floor(q);
        let seed=random(cell);
        let mask=step(0.24,fract(q.x))*step(0.37,fract(q.y));
        let power=smoothstep(0.38,0.58,seed+0.16*sin(seed*85.+t*0.73));
        let color=select(window,vec3(0.04,0.24,1.),seed>0.89);
        lit=glint*0.33+paint*light+color*mask*power*(0.8+seed);
    } else if finish< -1.5 && finish> -2.5 {
        // Thin-film photovoltaic cells and the conductors between wafers.
        let q=pos*vec2(6.,9.);
        let cell=fract(q);
        let grid=step(0.952,max(cell.x,cell.y));
        let colour=mix(vec3(0.003,0.015,0.076),vec3(0.011,0.061,0.24),random(floor(q)));
        lit=mix(colour,vec3(0.15,0.24,0.46),grid)*light+glint+colour*0.28;
    }
    let scan=0.52+0.23*sin(15.*in.world_position.y-t*3.);
    return vec4(mix(lit,tint.rgb*(scan+grazing+key),tint.a),1.);
}
