//! A material for tall things that gets out of the way of the player.
//!
//! Whatever uses it is cut away where it hides the player or the ground close
//! around them, leaving a thin screen of pixels to show it is still there. Only
//! boxes on the camera's side of the player are affected, and they cast their
//! shadows as before.
//!
//! Meant for walls, and later large props. Each box must be its own instance (or
//! node), with its origin telling which side of the player it is on.

use godot::classes::{Shader, ShaderMaterial};
use godot::prelude::*;

const SHADER: &str = "
shader_type spatial;

uniform vec4 albedo : source_color;
// The player's place in the world.
uniform vec3 player;
// How far around the player stays in sight; at zero nothing is cut.
uniform float radius;
// How far north the line of sight moves for each unit it drops.
uniform float lean;

varying vec3 world;
// How far towards the camera the whole box stands from the player.
varying float south;

// The height at which the close range is looked at.
const float SIGHT_HEIGHT = 0.4;
// Width of the fading edge.
const float FADE = 0.75;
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
    south = MODEL_MATRIX[3].z - player.z;
}

void fragment() {
    ALBEDO = albedo.rgb;
    ROUGHNESS = 1.0;
    if (!IN_SHADOW_PASS && radius > 0.0) {
        // Where the line of sight through this point carries on to.
        float beyond = world.z - (world.y - SIGHT_HEIGHT) * lean;
        float away = distance(vec2(world.x, beyond), player.xz);
        float cut = (1.0 - smoothstep(radius, radius + FADE, away))
            * smoothstep(0.0, 0.8, south) * (1.0 - TRACE);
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
    material.set_shader_parameter("radius", &0.0_f32.to_variant());
    material
}

/// Keeps what is within `radius` of `player` in sight.
pub fn reveal(material: &mut Gd<ShaderMaterial>, player: Vector3, radius: f32) {
    material.set_shader_parameter("player", &player.to_variant());
    material.set_shader_parameter("radius", &radius.to_variant());
}
