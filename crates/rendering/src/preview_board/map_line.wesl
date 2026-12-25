import package::colorgrade::lut::colorgrade;
import bevy_pbr::render::{
    mesh_view_bindings::globals,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var line_strip: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var line_sampler: sampler;

@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var first_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var wave_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104)
var second_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105)
var<uniform> first_flow: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106)
var<uniform> second_flow: vec4<f32>;

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    // U follows the polyline. V runs from one strip edge to the other.
    let uv = vertex.uv;
    let texel = textureSample(line_strip, line_sampler, uv);
    let edge = min(uv.y, 1.0 - uv.y);
    let feather = clamp(fwidth(uv.y), 0.0001, 0.5);
    let coverage = smoothstep(0.0, feather, edge);

    var surface = pbr_input_from_standard_material(vertex, front);
    surface.material.base_color *= vec4<f32>(texel.rgb, texel.a * coverage);
    // World coordinates keep waves continuous across clipped hex boundaries.
    if first_flow.z > 0.0 {
        let pos = surface.world_position.xz;
        let uv1 = pos * first_flow.z + globals.time * first_flow.xy;
        let uv2 = pos * second_flow.z + globals.time * second_flow.xy;
        let a = textureSample(first_normal, wave_sampler, uv1).rg;
        let b = textureSample(second_normal, wave_sampler, uv2).rg;
        // Keep the painted banks matte and damp the ripples on narrow strips.
        let channel = smoothstep(0.04, 0.28, edge) * texel.a;
        let detail = 1.0 - smoothstep(0.03, 0.22, feather);
        let slope = (a + b - vec2<f32>(1.0)) * channel * detail;
        surface.N = normalize(surface.N + vec3<f32>(slope.x, 0.0, slope.y));
        surface.material.perceptual_roughness = mix(0.95, 0.3, channel);
    }
    var result: FragmentOutput;
    result.color = colorgrade(main_pass_post_lighting_processing(surface, apply_pbr_lighting(surface)));
    return result;
}
