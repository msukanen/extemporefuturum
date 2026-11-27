//! Godot node that draws a generated [Map] for looking at.

use std::collections::BTreeMap;

use godot::classes::base_material_3d::{Flags, ShadingMode, Transparency};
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
    CollapseParams, Cover, DEFAULT_FLOOD_WARNING_MS, DEFAULT_WARNING_MS, Dig, MAX_RIVER_WIDTH,
    MAX_TWIST_NOISE, MAX_WET_MARGIN, Map, MapParams, RiverParams, Tile, TilePos,
};
use crate::rng::mix;

/// Downward tilt of the camera, in degrees. The camera never rotates.
const CAMERA_PITCH: f32 = 55.0;
const CAMERA_DISTANCE: f32 = 150.0;
const WALL_HEIGHT: f32 = 1.5;
/// Floor is solid this far down, to form the banks of rivers.
const FLOOR_DEPTH: f32 = 0.6;
/// How far water lies below the floor.
const WATER_DROP: f32 = 0.3;
const WATER_DEPTH: f32 = 0.3;
/// Height of an untouched heap of rubble; it sinks as it is dug.
const RUBBLE_HEIGHT: f32 = 1.0;
/// Digging effort spent per click.
const CLICK_EFFORT: u32 = 1;
/// Most collapses the preview asks for.
const MAX_PREVIEW_COLLAPSES: u32 = 40;
/// How close to the pointer a collapse called by key lands.
const POINTER_RADIUS: i32 = 6;
/// Specks moving over each threatened tile.
const SPECKS_PER_TILE: u32 = 3;
/// The height dust falls from.
const DUST_HEIGHT: f32 = 3.0;
/// Furthest the camera is shaken, in world units.
const SHAKE: f32 = 0.35;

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
    /// How many collapses to try for.
    #[export]
    collapse_count: u32,
    /// Corridor tiles filled by each collapse.
    #[export]
    collapse_depth: i32,
    /// Clicks needed to clear a tile of rubble.
    #[export]
    rubble_effort: u32,
    /// Whether collapses may cut places off until dug through.
    #[export]
    may_cut_off: bool,

    /// The map on screen, including any digging done to it.
    map: Option<Map>,
    warning: Option<Warning>,
    /// Running time, which drives the warning's animation.
    clock: f64,
    /// Time not yet passed on to the map, being less than a millisecond.
    leftover_ms: f64,
    /// Collapses called by key so far, to vary where they land.
    calls: u64,
    /// Momentary camera offset.
    shake: Vector3,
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
            collapse_count: 4,
            collapse_depth: defaults.collapses.depth,
            rubble_effort: defaults.collapses.effort,
            may_cut_off: defaults.collapses.may_cut_off,
            map: None,
            warning: None,
            clock: 0.0,
            leftover_ms: 0.0,
            calls: 0,
            shake: Vector3::ZERO,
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
        self.pass_time(delta);
    }

    fn unhandled_input(&mut self, event: Gd<InputEvent>) {
        let event = match event.try_cast::<InputEventKey>() {
            Ok(key) => {
                if key.is_pressed() && !key.is_echo() {
                    match key.get_keycode() {
                        Key::SPACE => self.show_seed(self.seed.wrapping_add(1)),
                        Key::BACKSPACE => self.show_seed(self.seed.wrapping_sub(1)),
                        Key::F => self.fit_view(),
                        Key::TAB => self.toggle_help(),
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
                        Key::G => self.adjust_collapses(-1),
                        Key::H => self.adjust_collapses(1),
                        Key::B => {
                            self.set_collapses(i64::from(self.collapse_count), !self.may_cut_off);
                        }
                        Key::X => self.collapse_at_pointer(DEFAULT_WARNING_MS),
                        Key::Y => self.collapse_at_pointer(0),
                        Key::U => {
                            self.threaten_river(i64::from(DEFAULT_FLOOD_WARNING_MS));
                        }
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
                    MouseButton::LEFT => self.dig_under(button.get_position()),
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

    /// Changes the collapses asked for and redraws the same map, keeping the
    /// view where it is. Any digging done is undone.
    #[func]
    pub fn set_collapses(&mut self, count: i64, may_cut_off: bool) {
        self.collapse_count = count.clamp(0, i64::from(MAX_PREVIEW_COLLAPSES)) as u32;
        self.may_cut_off = may_cut_off;
        self.rebuild();
    }

    /// Digs once at tile `x`, `y`. False if there is no rubble there.
    #[func]
    pub fn dig(&mut self, x: i32, y: i32) -> bool {
        let dug = self
            .map
            .as_mut()
            .and_then(|map| map.dig(TilePos::new(x, y), CLICK_EFFORT));
        if let Some(outcome) = dug {
            if outcome == Dig::Cleared {
                godot_print!("Cleared the rubble at {x}, {y}.");
            }
            self.draw();
        }
        dug.is_some()
    }

    /// Threatens a collapse near tile `x`, `y`, to fall after `warning_ms`
    /// (zero for a trap). False if there is no suitable spot.
    #[func]
    pub fn threaten(&mut self, x: i32, y: i32, warning_ms: i64) -> bool {
        let params = self.params().collapses;
        self.calls += 1;
        let seed = mix(self.seed as u64 ^ mix(self.calls));
        let warning_ms = warning_ms.clamp(0, 60_000) as u32;
        let near = Some((TilePos::new(x, y), POINTER_RADIUS));
        let found = self.map.as_mut().is_some_and(|map| {
            map.threaten_collapse(seed, &params, near, warning_ms).is_some()
        });
        if found {
            self.show_warning();
        } else {
            godot_print!("No safe spot for a collapse near {x}, {y}.");
        }
        found
    }

    /// The tiles currently under threat, as `(x, y)` pairs.
    #[func]
    pub fn threatened_positions(&self) -> Array<Vector2i> {
        self.map
            .iter()
            .flat_map(|map| map.threats())
            .flat_map(|threat| threat.tiles())
            .map(|pos| Vector2i::new(pos.x, pos.y))
            .collect()
    }

    /// Threatens a river, to break in after `warning_ms`. False if it would
    /// flood nothing new.
    #[func]
    pub fn threaten_river(&mut self, warning_ms: i64) -> bool {
        let params = self.params().river;
        self.calls += 1;
        let seed = mix(self.seed as u64 ^ mix(self.calls));
        let warning_ms = warning_ms.clamp(0, 60_000) as u32;
        let found = self
            .map
            .as_mut()
            .is_some_and(|map| map.threaten_river(seed, &params, warning_ms).is_some());
        if found {
            self.show_warning();
        }
        found
    }

    /// The tiles a pending river is going to flood, as `(x, y)` pairs.
    #[func]
    pub fn flooding_positions(&self) -> Array<Vector2i> {
        self.pending(Peril::Water)
            .0
            .iter()
            .map(|pos| Vector2i::new(pos.x, pos.y))
            .collect()
    }

    /// Tiles of rubble left on the map, as `(x, y)` pairs.
    #[func]
    pub fn rubble_positions(&self) -> Array<Vector2i> {
        self.map
            .iter()
            .flat_map(Map::rubble_tiles)
            .map(|(pos, _)| Vector2i::new(pos.x, pos.y))
            .collect()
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
            collapses: CollapseParams {
                count: self.collapse_count.min(MAX_PREVIEW_COLLAPSES),
                depth: self.collapse_depth,
                effort: self.rubble_effort,
                may_cut_off: self.may_cut_off,
            },
        }
    }

    fn adjust_collapses(&mut self, change: i64) {
        self.set_collapses(i64::from(self.collapse_count) + change, self.may_cut_off);
    }

    fn collapse_at_pointer(&mut self, warning_ms: u32) {
        let Some(screen) = self
            .base()
            .get_viewport()
            .map(|viewport| viewport.get_mouse_position())
        else {
            return;
        };
        let Some(camera) = self.camera.as_ref() else {
            return;
        };
        let from = camera.project_ray_origin(screen);
        let towards = camera.project_ray_normal(screen);
        let ground = from - towards * (from.y / towards.y);
        let (x, y) = (ground.x.round() as i32, ground.z.round() as i32);
        self.threaten(x, y, i64::from(warning_ms));
    }

    /// Advances whatever the map has pending and animates the warnings.
    fn pass_time(&mut self, delta: f64) {
        self.clock += delta;
        self.leftover_ms += delta * 1000.0;
        let whole = self.leftover_ms.floor();
        self.leftover_ms -= whole;
        let Some(map) = self.map.as_mut() else {
            return;
        };
        let happened = map.tick(whole as u32);
        if !happened.is_empty() {
            if !happened.rocks.is_empty() {
                godot_print!("Rocks fall on {} tiles.", happened.rocks.len());
            }
            if !happened.water.is_empty() {
                godot_print!("Water floods {} tiles.", happened.water.len());
                self.bounds = map.bounds();
            }
            self.draw();
            self.show_warning();
        }
        self.animate_warning();
    }

    /// The tiles under one kind of threat, and how urgent it is: from 0 when
    /// the latest warning starts to 1 when its time is up.
    fn pending(&self, peril: Peril) -> (Vec<TilePos>, f32) {
        let Some(map) = self.map.as_ref() else {
            return (Vec::new(), 0.0);
        };
        let threats: Vec<(&[TilePos], u32, u32)> = match peril {
            Peril::Rocks => map
                .threats()
                .iter()
                .map(|t| (t.tiles(), t.remaining_ms(), t.warning_ms()))
                .collect(),
            Peril::Water => map
                .river_threats()
                .iter()
                .map(|t| (t.tiles(), t.remaining_ms(), t.warning_ms()))
                .collect(),
        };
        let urgency = threats
            .iter()
            .map(|&(_, left, whole)| 1.0 - left as f32 / whole.max(1) as f32)
            .fold(0.0, f32::max);
        let tiles = threats.iter().flat_map(|&(tiles, ..)| tiles.iter().copied()).collect();
        (tiles, urgency)
    }

    /// Rebuilds the markers and specks over every threatened tile.
    fn show_warning(&mut self) {
        if let Some(mut old) = self.warning.take() {
            old.holder.queue_free();
        }
        let mut holder = Node3D::new_alloc();
        let mut zones = Vec::new();
        for peril in [Peril::Rocks, Peril::Water] {
            let (tiles, _) = self.pending(peril);
            if tiles.is_empty() {
                continue;
            }
            // Markers show through walls: the warning must not be missed.
            let mut glow = StandardMaterial3D::new_gd();
            glow.set_shading_mode(ShadingMode::UNSHADED);
            glow.set_transparency(Transparency::ALPHA);
            glow.set_flag(Flags::DISABLE_DEPTH_TEST, true);
            holder.add_child(&instances(&tiles, Vector3::new(0.9, 0.05, 0.9), 0.05, &glow));

            let mut paint = StandardMaterial3D::new_gd();
            paint.set_albedo(match peril {
                Peril::Rocks => Color::from_rgb(0.85, 0.76, 0.62),
                Peril::Water => Color::from_rgb(0.75, 0.95, 1.0),
            });
            paint.set_shading_mode(ShadingMode::UNSHADED);
            paint.set_flag(Flags::DISABLE_DEPTH_TEST, true);
            let size = match peril {
                Peril::Rocks => Vector3::new(0.14, 0.3, 0.14),
                Peril::Water => Vector3::new(0.2, 0.2, 0.2),
            };
            let motes: Vec<TilePos> = tiles
                .iter()
                .flat_map(|&pos| (0..SPECKS_PER_TILE).map(move |_| pos))
                .collect();
            let specks = instances(&motes, size, 0.0, &paint);
            holder.add_child(&specks);
            zones.push(Zone { peril, glow, specks, motes });
        }
        if zones.is_empty() {
            holder.free();
            self.shake = Vector3::ZERO;
            self.place_camera();
            return;
        }
        self.base_mut().add_child(&holder);
        self.warning = Some(Warning { holder, zones });
        self.animate_warning();
    }

    /// Pulses the markers, moves the specks and shakes the camera, all of it
    /// more urgently as the time runs out. Dust falls where rocks will, and
    /// water wells up where a river will.
    fn animate_warning(&mut self) {
        let clock = self.clock;
        let rocks = self.pending(Peril::Rocks).1;
        let water = self.pending(Peril::Water).1;
        let Some(warning) = self.warning.as_mut() else {
            return;
        };
        let pulse = (clock * 14.0).sin() as f32 * 0.5 + 0.5;
        let alpha = 0.25 + 0.45 * pulse;
        for zone in &mut warning.zones {
            let color = match zone.peril {
                // Orange to red.
                Peril::Rocks => Color::from_rgba(1.0, 0.25 * (1.0 - rocks) + 0.05, 0.05, alpha),
                // Pale to vivid blue.
                Peril::Water => {
                    Color::from_rgba(0.35 * (1.0 - water), 0.75 - 0.35 * water, 1.0, alpha)
                }
            };
            zone.glow.set_albedo(color);
            let Some(mut multimesh) = zone.specks.get_multimesh() else {
                continue;
            };
            for (index, pos) in (0..).zip(&zone.motes) {
                // Each speck has its own spot and moment within the cycle.
                let hash = mix(index as u64 + 1);
                let part = |shift: u32| ((hash >> shift) & 0xff) as f32 / 255.0;
                let height = match zone.peril {
                    Peril::Rocks => {
                        DUST_HEIGHT * (1.0 - (clock as f32 * 1.4 + part(0)).fract())
                    }
                    // Bubbling higher as the water nears.
                    Peril::Water => {
                        (clock as f32 * 2.2 + part(0)).fract() * (0.3 + 0.9 * water)
                    }
                };
                let origin = Vector3::new(
                    pos.x as f32 + part(8) - 0.5,
                    height,
                    pos.y as f32 + part(16) - 0.5,
                );
                multimesh.set_instance_transform(index, Transform3D::new(Basis::IDENTITY, origin));
            }
        }

        let urgency = rocks.max(water);
        let strength = SHAKE * urgency * urgency;
        self.shake = Vector3::new(
            (clock * 53.0).sin() as f32,
            0.0,
            (clock * 71.0).cos() as f32,
        ) * strength;
        self.place_camera();
    }

    /// Digs the rubble seen at a point on the screen.
    fn dig_under(&mut self, screen: Vector2) {
        let Some(camera) = self.camera.as_ref() else {
            return;
        };
        let from = camera.project_ray_origin(screen);
        let towards = camera.project_ray_normal(screen);
        // Follow the line of sight down through the height of the rubble.
        let hit = (0..=10)
            .rev()
            .map(|step| {
                let height = RUBBLE_HEIGHT * step as f32 / 10.0;
                let point = from + towards * ((height - from.y) / towards.y);
                (point, height)
            })
            .find_map(|(point, height)| {
                let pos = TilePos::new(point.x.round() as i32, point.z.round() as i32);
                let left = self.map.as_ref()?.rubble(pos)?;
                (height <= self.heap_height(left)).then_some(pos)
            });
        if let Some(pos) = hit {
            self.dig(pos.x, pos.y);
        }
    }

    /// How tall rubble stands with `left` effort still to go.
    fn heap_height(&self, left: u32) -> f32 {
        let share = left as f32 / self.rubble_effort.max(1) as f32;
        RUBBLE_HEIGHT * share.clamp(0.25, 1.0)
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

    /// Generates the map afresh and draws it.
    fn rebuild(&mut self) {
        let map = Map::generate(self.seed as u64, &self.params());
        self.bounds = map.bounds();
        self.map = Some(map);
        self.draw();
        self.show_warning(); // clears any warning left from the old map
    }

    fn draw(&mut self) {
        let Some(map) = self.map.take() else {
            return;
        };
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
        // One batch for each stage of digging.
        let mut heaps: BTreeMap<u32, Vec<TilePos>> = BTreeMap::new();
        for (pos, left) in map.rubble_tiles() {
            heaps.entry(left).or_default().push(pos);
        }
        for (left, tiles) in heaps {
            let height = self.heap_height(left);
            let color = Color::from_rgb(0.62, 0.30, 0.16);
            holder.add_child(&batch(&tiles, height, height / 2.0, color));
        }
        self.base_mut().add_child(&holder);
        self.tiles = Some(holder);

        if let Some(label) = self.label.as_mut() {
            label.set_text(&format!(
                "Seed {}   locations {}   corridors {}\n\
                 Space / Backspace: next / previous seed\n\
                 WASD or arrows: pan   wheel: zoom   F: fit   Tab: hide help\n\
                 Q / E: twist noise {}   Z / C: twisting corridors {}%\n\
                 R / T: wider pockets kept {}%\n\
                 V: river {}   N / M: river width {}\n\
                 G / H: collapses asked {}   B: may cut off: {}\n\
                 Left click: dig rubble ({} tiles left)\n\
                 X: collapse near pointer, with warning   Y: sprung trap\n\
                 U: river bursts in, with warning",
                self.seed,
                map.locations().len(),
                map.links().len(),
                self.twist_noise,
                self.twisting_percent,
                self.pocket_percent,
                if self.river_percent == 0 { "off" } else { "on" },
                self.river_width,
                self.collapse_count,
                if self.may_cut_off { "yes" } else { "no" },
                map.rubble_tiles().count(),
            ));
        }
        self.map = Some(map);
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
        let text_height = self
            .label
            .as_ref()
            .filter(|label| label.is_visible())
            .map_or(0.0, |label| label.get_position().y + label.get_minimum_size().y);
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

    /// Shows or hides the on-screen help, leaving the view as it is. The next
    /// fit uses whatever room there is then.
    fn toggle_help(&mut self) {
        if let Some(label) = self.label.as_mut() {
            let visible = label.is_visible();
            label.set_visible(!visible);
        }
    }

    fn scale_zoom(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(8.0, 600.0);
        self.place_camera();
    }

    fn place_camera(&mut self) {
        let pitch = CAMERA_PITCH.to_radians();
        let back = Vector3::new(0.0, pitch.sin(), pitch.cos()) * CAMERA_DISTANCE;
        let position = self.focus + back + self.shake;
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

/// What is on screen to announce what is about to happen.
struct Warning {
    holder: Gd<Node3D>,
    zones: Vec<Zone>,
}

/// A kind of danger that gives warning.
#[derive(Clone, Copy)]
enum Peril {
    Rocks,
    Water,
}

/// The marked tiles of one kind of danger.
struct Zone {
    peril: Peril,
    /// Material of the pulsing markers.
    glow: Gd<StandardMaterial3D>,
    /// Falling dust or welling water.
    specks: Gd<MultiMeshInstance3D>,
    /// The tile each speck belongs to.
    motes: Vec<TilePos>,
}

/// One box per tile, drawn as a single batch.
fn batch(tiles: &[TilePos], height: f32, y: f32, color: Color) -> Gd<MultiMeshInstance3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_albedo(color);
    instances(tiles, Vector3::new(1.0, height, 1.0), y, &material)
}

/// A box of the given size and material for each listed tile, centred at height
/// `y`.
fn instances(
    tiles: &[TilePos],
    size: Vector3,
    y: f32,
    material: &Gd<StandardMaterial3D>,
) -> Gd<MultiMeshInstance3D> {
    let mut mesh = BoxMesh::new_gd();
    mesh.set_size(size);
    mesh.set_material(material);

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
