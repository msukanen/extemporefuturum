//! Godot node that draws a generated [Map] for looking at.

use godot::classes::camera_3d::ProjectionType;
use godot::classes::environment::{AmbientSource, BgMode};
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{
    BoxMesh, Camera3D, CanvasLayer, DirectionalLight3D, Environment, INode3D, Input, InputEvent,
    InputEventKey, InputEventMouseButton, Label, MultiMesh, MultiMeshInstance3D, Node3D,
    StandardMaterial3D, WorldEnvironment,
};
use godot::global::{Key, MouseButton};
use godot::prelude::*;

use crate::map::{
    Cover, MAX_RIVER_WIDTH, MAX_TWIST_NOISE, MAX_WET_MARGIN, Map, MapParams, RiverParams, Tile,
    TilePos,
};

/// Downward tilt of the camera, in degrees. The camera never rotates.
const CAMERA_PITCH: f32 = 55.0;
const CAMERA_DISTANCE: f32 = 150.0;
const WALL_HEIGHT: f32 = 1.5;
/// Floor is solid this far down, to form the banks of rivers.
const FLOOR_DEPTH: f32 = 0.6;
/// How far water lies below the floor.
const WATER_DROP: f32 = 0.3;
const WATER_DEPTH: f32 = 0.3;

/// Shows one map. One tile is one unit; map `x`/`y` run along world X/Z.
#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct MapView {
    /// Seed of the map on screen.
    #[export]
    seed: i64,
    #[export]
    locations: u32,
    /// Chance, out of 100, for each corridor to twist.
    #[export]
    twisting_percent: u32,
    /// How hard twisting corridors wander, 0 to [MAX_TWIST_NOISE].
    #[export]
    twist_noise: u32,
    #[export]
    extra_loops: u32,
    #[export]
    corridor_width: i32,
    /// Chance, out of 100, for each over-wide spot to stay as a pocket.
    #[export]
    pocket_percent: u32,
    /// Chance, out of 100, for a map to have a river.
    #[export]
    river_percent: u32,
    #[export]
    river_width: i32,
    /// How many tiles of floor beside a river are wet.
    #[export]
    wet_margin: i32,

    tiles: Option<Gd<Node3D>>,
    camera: Option<Gd<Camera3D>>,
    label: Option<Gd<Label>>,
    /// Corner tiles of the map on screen.
    bounds: (TilePos, TilePos),
    /// Ground point in the middle of the screen.
    focus: Vector3,
    /// Height of the visible area, in world units.
    zoom: f32,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for MapView {
    fn init(base: Base<Node3D>) -> Self {
        let defaults = MapParams::default();
        Self {
            seed: 1,
            locations: defaults.locations,
            twisting_percent: defaults.twisting_percent,
            twist_noise: defaults.twist_noise,
            extra_loops: defaults.extra_loops,
            corridor_width: defaults.corridor_width,
            pocket_percent: defaults.pocket_percent,
            // Unlike the library default, the preview starts with a river.
            river_percent: 100,
            river_width: defaults.river.width,
            wet_margin: defaults.river.wet_margin,
            tiles: None,
            camera: None,
            label: None,
            bounds: (TilePos::new(0, 0), TilePos::new(0, 0)),
            focus: Vector3::ZERO,
            zoom: 40.0,
            base,
        }
    }

    fn ready(&mut self) {
        self.add_lighting();
        self.add_camera();
        self.add_label();
        self.show_seed(self.seed);
    }

    fn process(&mut self, delta: f64) {
        let input = Input::singleton();
        let held = |a: Key, b: Key| input.is_key_pressed(a) || input.is_key_pressed(b);
        let axis = |negative: bool, positive: bool| {
            f32::from(u8::from(positive)) - f32::from(u8::from(negative))
        };
        let x = axis(held(Key::A, Key::LEFT), held(Key::D, Key::RIGHT));
        let z = axis(held(Key::W, Key::UP), held(Key::S, Key::DOWN));
        if x != 0.0 || z != 0.0 {
            self.focus += Vector3::new(x, 0.0, z) * (self.zoom * delta as f32);
            self.place_camera();
        }
    }

    fn unhandled_input(&mut self, event: Gd<InputEvent>) {
        let event = match event.try_cast::<InputEventKey>() {
            Ok(key) => {
                if key.is_pressed() && !key.is_echo() {
                    match key.get_keycode() {
                        Key::SPACE => self.show_seed(self.seed.wrapping_add(1)),
                        Key::BACKSPACE => self.show_seed(self.seed.wrapping_sub(1)),
                        Key::F => self.fit_view(),
                        Key::Q => self.adjust_twist(-10, 0),
                        Key::E => self.adjust_twist(10, 0),
                        Key::Z => self.adjust_twist(0, -10),
                        Key::C => self.adjust_twist(0, 10),
                        Key::R => self.set_pockets(i64::from(self.pocket_percent) - 10),
                        Key::T => self.set_pockets(i64::from(self.pocket_percent) + 10),
                        Key::V => {
                            let percent = if self.river_percent == 0 { 100 } else { 0 };
                            self.set_river(percent, i64::from(self.river_width));
                        }
                        Key::N => self.adjust_river_width(-1),
                        Key::M => self.adjust_river_width(1),
                        _ => {}
                    }
                }
                return;
            }
            Err(other) => other,
        };
        if let Ok(button) = event.try_cast::<InputEventMouseButton>() {
            if button.is_pressed() {
                match button.get_button_index() {
                    MouseButton::WHEEL_UP => self.scale_zoom(1.0 / 1.15),
                    MouseButton::WHEEL_DOWN => self.scale_zoom(1.15),
                    _ => {}
                }
            }
        }
    }
}

#[godot_api]
impl MapView {
    /// Generates and shows the map for `seed`, fitted to the screen.
    #[func]
    pub fn show_seed(&mut self, seed: i64) {
        self.seed = seed;
        self.rebuild();
        self.fit_view();
    }

    /// Changes how twisty the corridors are and redraws the same map, keeping
    /// the view where it is. `noise` is clamped to 0..=[MAX_TWIST_NOISE] and
    /// `percent` to 0..=100.
    #[func]
    pub fn set_twist(&mut self, noise: i64, percent: i64) {
        self.twist_noise = noise.clamp(0, i64::from(MAX_TWIST_NOISE)) as u32;
        self.twisting_percent = percent.clamp(0, 100) as u32;
        self.rebuild();
    }

    /// Changes the share of wider pockets kept, clamped to 0..=100, and redraws
    /// the same map, keeping the view where it is.
    #[func]
    pub fn set_pockets(&mut self, percent: i64) {
        self.pocket_percent = percent.clamp(0, 100) as u32;
        self.rebuild();
    }

    /// Changes the chance of a river and its width, and redraws the same map,
    /// keeping the view where it is. Both values are clamped to their ranges.
    #[func]
    pub fn set_river(&mut self, percent: i64, width: i64) {
        self.river_percent = percent.clamp(0, 100) as u32;
        self.river_width = width.clamp(1, i64::from(MAX_RIVER_WIDTH)) as i32;
        self.rebuild();
    }
}

impl MapView {
    fn params(&self) -> MapParams {
        MapParams {
            locations: self.locations,
            twisting_percent: self.twisting_percent,
            twist_noise: self.twist_noise,
            extra_loops: self.extra_loops,
            corridor_width: self.corridor_width.clamp(1, 6),
            pocket_percent: self.pocket_percent,
            river: RiverParams {
                chance_percent: self.river_percent,
                width: self.river_width,
                wet_margin: self.wet_margin.clamp(0, MAX_WET_MARGIN),
            },
        }
    }

    fn adjust_river_width(&mut self, change: i64) {
        self.set_river(
            i64::from(self.river_percent),
            i64::from(self.river_width) + change,
        );
    }

    fn adjust_twist(&mut self, noise: i64, percent: i64) {
        self.set_twist(
            i64::from(self.twist_noise) + noise,
            i64::from(self.twisting_percent) + percent,
        );
    }

    fn rebuild(&mut self) {
        let map = Map::generate(self.seed as u64, &self.params());

        if let Some(mut old) = self.tiles.take() {
            old.queue_free();
        }
        let mut holder = Node3D::new_alloc();
        // Dry floor only: anything covered is drawn as its cover.
        let floor = |kind: Tile| -> Vec<TilePos> {
            map.tiles()
                .filter(|&(pos, tile)| tile == kind && map.cover(pos).is_none())
                .map(|(pos, _)| pos)
                .collect()
        };
        let covered = |kind: Cover| -> Vec<TilePos> {
            map.covers().filter(|&(_, cover)| cover == kind).map(|(pos, _)| pos).collect()
        };
        for (tiles, color) in [
            (floor(Tile::Room), Color::from_rgb(0.72, 0.60, 0.42)),
            (floor(Tile::Corridor), Color::from_rgb(0.40, 0.50, 0.62)),
            (covered(Cover::Wet), Color::from_rgb(0.40, 0.38, 0.24)),
        ] {
            holder.add_child(&batch(&tiles, FLOOR_DEPTH, -FLOOR_DEPTH / 2.0, color));
        }
        for (tiles, color) in [
            (covered(Cover::Shallow), Color::from_rgb(0.18, 0.55, 0.58)),
            (covered(Cover::Deep), Color::from_rgb(0.05, 0.24, 0.40)),
        ] {
            let y = -WATER_DROP - WATER_DEPTH / 2.0;
            holder.add_child(&batch(&tiles, WATER_DEPTH, y, color));
        }
        // Walls reach down as far as the floor, so no gap shows beside water.
        let walls: Vec<TilePos> = map.walls().into_iter().collect();
        holder.add_child(&batch(
            &walls,
            WALL_HEIGHT + FLOOR_DEPTH,
            (WALL_HEIGHT - FLOOR_DEPTH) / 2.0,
            Color::from_rgb(0.34, 0.31, 0.30),
        ));
        self.base_mut().add_child(&holder);
        self.tiles = Some(holder);

        if let Some(label) = self.label.as_mut() {
            label.set_text(&format!(
                "Seed {}   locations {}   corridors {}\n\
                 Space / Backspace: next / previous seed\n\
                 WASD or arrows: pan   wheel: zoom   F: fit\n\
                 Q / E: twist noise {}   Z / C: twisting corridors {}%\n\
                 R / T: wider pockets kept {}%\n\
                 V: river {}   N / M: river width {}",
                self.seed,
                map.locations().len(),
                map.links().len(),
                self.twist_noise,
                self.twisting_percent,
                self.pocket_percent,
                if self.river_percent == 0 { "off" } else { "on" },
                self.river_width,
            ));
        }
        self.bounds = map.bounds();
    }

    /// Centres on the map and zooms until all of it is visible.
    fn fit_view(&mut self) {
        let (min, max) = self.bounds;
        let width = (max.x - min.x + 1) as f32;
        let depth = (max.y - min.y + 1) as f32;
        self.focus = Vector3::new((min.x + max.x) as f32 / 2.0, 0.0, (min.y + max.y) as f32 / 2.0);

        let screen = self
            .base()
            .get_viewport()
            .map_or(Vector2::new(1280.0, 720.0), |viewport| viewport.get_visible_rect().size);
        // The share of the screen's height left free below the help text.
        let text_height = self.label.as_ref().map_or(0.0, |label| {
            label.get_position().y + label.get_minimum_size().y
        });
        let free = (1.0 - text_height / screen.y.max(1.0)).clamp(0.5, 1.0);

        // Tilting the camera foreshortens the ground along Z.
        let slope = CAMERA_PITCH.to_radians().sin();
        let height = depth * slope + WALL_HEIGHT;
        let aspect = screen.x / screen.y.max(1.0);
        self.zoom = (height / free).max(width / aspect) * 1.05;
        // Looking further north moves the map down, away from the text.
        self.focus.z -= self.zoom * (1.0 - free) / 2.0 / slope;
        self.place_camera();
    }

    fn scale_zoom(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(8.0, 600.0);
        self.place_camera();
    }

    fn place_camera(&mut self) {
        let pitch = CAMERA_PITCH.to_radians();
        let position = self.focus + Vector3::new(0.0, pitch.sin(), pitch.cos()) * CAMERA_DISTANCE;
        let zoom = self.zoom;
        if let Some(camera) = self.camera.as_mut() {
            camera.set_position(position);
            camera.set_size(zoom);
        }
    }

    fn add_camera(&mut self) {
        let mut camera = Camera3D::new_alloc();
        camera.set_projection(ProjectionType::ORTHOGONAL);
        camera.set_rotation_degrees(Vector3::new(-CAMERA_PITCH, 0.0, 0.0));
        camera.set_far(1000.0);
        self.base_mut().add_child(&camera);
        camera.make_current();
        self.camera = Some(camera);
    }

    fn add_lighting(&mut self) {
        let mut sun = DirectionalLight3D::new_alloc();
        sun.set_rotation_degrees(Vector3::new(-60.0, -35.0, 0.0));
        sun.set_shadow(true);
        self.base_mut().add_child(&sun);

        let mut environment = Environment::new_gd();
        environment.set_background(BgMode::COLOR);
        environment.set_bg_color(Color::from_rgb(0.05, 0.05, 0.07));
        environment.set_ambient_source(AmbientSource::COLOR);
        environment.set_ambient_light_color(Color::from_rgb(0.55, 0.55, 0.62));
        let mut world = WorldEnvironment::new_alloc();
        world.set_environment(&environment);
        self.base_mut().add_child(&world);
    }

    fn add_label(&mut self) {
        let mut layer = CanvasLayer::new_alloc();
        let mut label = Label::new_alloc();
        label.set_position(Vector2::new(12.0, 8.0));
        layer.add_child(&label);
        self.base_mut().add_child(&layer);
        self.label = Some(label);
    }
}

/// One box per tile, drawn as a single batch.
fn batch(tiles: &[TilePos], height: f32, y: f32, color: Color) -> Gd<MultiMeshInstance3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_albedo(color);
    let mut mesh = BoxMesh::new_gd();
    mesh.set_size(Vector3::new(1.0, height, 1.0));
    mesh.set_material(&material);

    let mut multimesh = MultiMesh::new_gd();
    multimesh.set_transform_format(TransformFormat::TRANSFORM_3D);
    multimesh.set_mesh(&mesh);
    multimesh.set_instance_count(tiles.len() as i32);
    for (index, pos) in (0..).zip(tiles) {
        let origin = Vector3::new(pos.x as f32, y, pos.y as f32);
        multimesh.set_instance_transform(index, Transform3D::new(Basis::IDENTITY, origin));
    }

    let mut instance = MultiMeshInstance3D::new_alloc();
    instance.set_multimesh(&multimesh);
    instance
}
