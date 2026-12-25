import package::colorgrade::lut::colorgrade;
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var surface = pbr_input_from_standard_material(vertex, front);
    surface.material.base_color = alpha_discard(
        surface.material.flags, surface.material.alpha_cutoff, surface.material.base_color
    );
    var result: FragmentOutput;
    result.color = colorgrade(main_pass_post_lighting_processing(surface, apply_pbr_lighting(surface)));
    return result;
}
