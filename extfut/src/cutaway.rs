//! A material for tall things that gets out of the way of what must stay in
//! sight.
//!
//! Whatever uses it is cut away where it hides a [Focus], such as the player, or
//! the ground close around one, leaving a thin screen of pixels to show it is
//! still there. Only things on the camera's side of a focus are affected, and
//! they cast their shadows as before.
//!
//! Meant for walls and large props. Each must be its own instance (or node),
//! with its origin telling where it stands in relation to a focus. Walls are cut
//! anywhere within reach of one, so only those hiding something should use this.
//! Things marked [only_in_front] are left alone when off to the side of it.

use godot::classes::{MeshInstance3D, Shader, ShaderMaterial};
use godot::prelude::*;

/// Most places kept in sight at once; the shader's arrays are this long.
pub const MAX_FOCI: usize = 8;

/// A place to keep in sight.
#[derive(Debug, Clone, Copy)]
pub struct Focus {
    pub position: Vector3,
    /// How far around it stays in sight.
    pub radius: f32,
}

const SHADER: &str = "
shader_type spatial;

uniform vec4 albedo : source_color;
// Places to keep in sight: where in the world, and in `w` how far around.
uniform vec4 foci[8];
// How many of those are in use.
uniform int focus_count;
// How far north the line of sight moves for each unit it drops.
uniform float lean;
// Half the width of a thing that is only cut when in front of a focus; negative
// for one cut anywhere within reach.
instance uniform float half_width = -1.0;

varying vec3 world;
// Where the whole thing stands on the ground.
varying vec2 stands;

// The height at which the close range is looked at.
const float SIGHT_HEIGHT = 0.4;
// Width of the fading edge.
const float FADE = 0.75;
// How near to the side of a focus a thing's edge starts to count as clear of
// it, and where it is wholly clear. The figure there is 0.35 to each side.
const float CLEARING = 0.2;
const float CLEAR = 0.45;
// Share of pixels left where the cut is complete.
const float TRACE = 0.125;
// Order in which the pixels of each 4 x 4 block drop out.
const float ORDER[16] = {
    0.0, 8.0, 2.0, 10.0,
    12.0, 4.0, 14.0, 6.0,
    3.0, 11.0, 1.0, 9.0,
    15.0, 7.0, 13.0, 5.0
};

void vertex() {
    world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
    stands = MODEL_MATRIX[3].xz;
}

void fragment() {
    ALBEDO = albedo.rgb;
    ROUGHNESS = 1.0;
    if (!IN_SHADOW_PASS && focus_count > 0) {
        // Where the line of sight through this point carries on to.
        float beyond = world.z - (world.y - SIGHT_HEIGHT) * lean;
        float cut = 0.0;
        for (int i = 0; i < focus_count; i++) {
            float radius = foci[i].w;
            float away = distance(vec2(world.x, beyond), foci[i].xz);
            float here = (1.0 - smoothstep(radius, radius + FADE, away))
                * smoothstep(0.0, 0.8, stands.y - foci[i].z);
            if (half_width >= 0.0) {
                float aside = abs(stands.x - foci[i].x) - half_width;
                here *= 1.0 - smoothstep(CLEARING, CLEAR, aside);
            }
            cut = max(cut, here);
        }
        cut *= 1.0 - TRACE;
        ivec2 pixel = ivec2(FRAGCOORD.xy) % 4;
        if (cut > (ORDER[pixel.y * 4 + pixel.x] + 0.5) / 16.0) {
            discard;
        }
    }
}
";

/// A cutaway material of one colour, for a camera tilted down by `pitch`
/// degrees and looking north. It cuts nothing until [reveal] is called.
pub fn material(albedo: Color, pitch: f32) -> Gd<ShaderMaterial> {
    let mut shader = Shader::new_gd();
    shader.set_code(SHADER);
    let mut material = ShaderMaterial::new_gd();
    material.set_shader(&shader);
    material.set_shader_parameter("albedo", &albedo.to_variant());
    material.set_shader_parameter("lean", &(1.0 / pitch.to_radians().tan()).to_variant());
    material.set_shader_parameter("focus_count", &0_i32.to_variant());
    material
}

/// Has `part`, which takes up `width` from side to side around its origin, cut
/// only when it stands in front of a focus rather than anywhere within reach.
pub fn only_in_front(part: &mut Gd<MeshInstance3D>, width: f32) {
    part.set_instance_shader_parameter("half_width", &(width / 2.0).to_variant());
}

/// Keeps the first [MAX_FOCI] of `foci` in sight, in place of any before.
pub fn reveal(material: &mut Gd<ShaderMaterial>, foci: &[Focus]) {
    let mut packed = [Vector4::ZERO; MAX_FOCI];
    for (slot, focus) in packed.iter_mut().zip(foci) {
        let Vector3 { x, y, z } = focus.position;
        *slot = Vector4::new(x, y, z, focus.radius);
    }
    let count = foci.len().min(MAX_FOCI) as i32;
    material.set_shader_parameter("foci", &PackedVector4Array::from(&packed[..]).to_variant());
    material.set_shader_parameter("focus_count", &count.to_variant());
}
