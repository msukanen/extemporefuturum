//! Extempore Futurum …

use godot::prelude::*;

mod body;
pub mod combat;
pub mod critter;
mod cutaway;
pub mod enemy;
pub mod equipment;
pub mod experience;
pub mod ground;
pub mod hoard;
pub mod inventory;
pub mod item;
pub mod map;
pub mod player;
pub mod quest;
pub mod rng;
pub mod save;
pub mod search;
pub mod stamina;
pub mod strength;
pub mod swimming;
mod test_window;
mod touch;
pub mod touch_pad;
pub mod trade;
mod trade_window;
mod load_window;
mod view;

struct ExtemporeFuturum;

#[gdextension]
unsafe impl ExtensionLibrary for ExtemporeFuturum {}

/// Smoke-test class: proves that Godot can see the Rust side.
#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ExtfutProbe {
    base: Base<Node>,
}

#[godot_api]
impl ExtfutProbe {
    /// Version of the loaded `extfut` library.
    #[func]
    fn version() -> GString {
        env!("CARGO_PKG_VERSION").into()
    }
}
