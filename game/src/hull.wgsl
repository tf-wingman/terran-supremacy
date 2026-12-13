#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings::{view, globals}}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> tint: vec4<f32>;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let v = normalize(view.world_position-in.world_position.xyz);
    let sun = normalize(vec3(0.64,0.82,-0.46));
    let reflected = reflect(-v,n);
    let key = max(0.,dot(n,sun));
    let earthshine = max(0.,dot(n,normalize(vec3(-0.63,0.42,0.49))));
    let fresnel = pow(1.-clamp(dot(n,v),0.,1.),3.);
    let sheen = pow(max(0.,dot(reflected,sun)),24.);
    let light = vec3(0.092,0.14,0.24)+key*vec3(1.85,1.39,1.07)+earthshine*vec3(0.38,0.58,0.98);
    let metal = in.color.rgb * light + vec3(0.9,0.7,0.45)*sheen;
    let glow = in.color.rgb*in.color.a;
    let grazing = vec3(0.15,0.34,0.59)*fresnel;
    let lit = metal + glow + grazing;
    let scan = 0.52+0.23*sin(15.*in.world_position.y-globals.time*3.);
    return vec4(mix(lit,tint.rgb*(scan+fresnel+key),tint.a),1.);
}
