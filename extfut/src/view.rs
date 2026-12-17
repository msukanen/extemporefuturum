//! Godot node that draws a generated [Map] with a [Player] roaming it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use godot::classes::base_material_3d::{BillboardMode, Flags, ShadingMode, Transparency};
use godot::classes::camera_3d::ProjectionType;
use godot::classes::control::{GrowDirection, LayoutPreset};
use godot::classes::environment::{AmbientSource, BgMode};
use godot::classes::label_3d::DrawFlags;
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::notify::Node3DNotification;
use godot::classes::{
    BoxMesh, Camera3D, CanvasLayer, CapsuleMesh, CylinderMesh, DirectionalLight3D, Environment,
    DisplayServer, INode3D, Input, InputEvent, InputEventKey, InputEventMouse,
    InputEventMouseButton, InputEventMouseMotion, Label, Os, ProjectSettings,
    Label3D, Material, Mesh, MeshInstance3D, MultiMesh, MultiMeshInstance3D, Node3D, PrimitiveMesh, QuadMesh,
    ShaderMaterial,
    SphereMesh, StandardMaterial3D, StyleBoxFlat, TorusMesh, WorldEnvironment,
};
use godot::builtin::Side;
use godot::global::{Key, MouseButton};
use godot::obj::Inherits;
use godot::prelude::*;

use crate::combat::{Blow, Target};
use crate::critter::{Flock, MAX_CRITTERS, Temper};
use crate::cutaway::{self, Focus};
use crate::enemy::{Build, ENEMY_RADIUS, Horde, MAX_ENEMIES, Mood};
use crate::ground::{Ground, MAX_SCATTERED, Pickup, Pile};
use crate::hoard::{Hoards, MAX_HOARDS, Unearthing, direction_to, trove};
use crate::inventory::Stack;
use crate::item::{FISHING_ROD, ItemKind, Material as Stuff, PLANK, TREASURE_MAP};
use crate::map::{
    ChasmParams, CollapseParams, Cover, DEFAULT_FLOOD_WARNING_MS, MAX_CHASM_WIDTH, DEFAULT_WARNING_MS, Dig, MAX_RIVER_WIDTH,
    MAX_PROPS, MAX_SECRETS, MAX_TWIST_NOISE, MAX_WET_MARGIN, Map, SecretParams, MapParams, Prop, PropKind, PropParams,
    RiverParams, StairParams, Tile, TilePos, Way,
};
use crate::item::Slot;
use crate::load_window::{Choice, LoadWindow, Offer};
use crate::save::{self, Level, SaveGame};
use crate::quest::{Errand, Goods, Latch, News as Errands, Quest, Receiver};
use crate::player::{
    Dug, Edge, Fished, Laid, PLAYER_RADIUS, PLAYER_STATS, PLAYER_STRENGTH, Player, Searching, Used,
};
use crate::rng::{Rng, mix};
use crate::strength::{MAX_STRENGTH, give_way};
use crate::swimming::MAX_SWIMMING;
use crate::test_window::{Entry, Kind, TestWindow};
use crate::touch::{Outcome, TouchControls};
use crate::touch_pad::{Insets, Mode, Pad, Rect as PadRect};
use crate::trade::{News, TRADER_RADIUS, Visits};
use crate::trade_window::{Order, Party, Pressed, Shelf, TradeWindow, money};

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
/// Height of the visible area when going back to following the player.
const PLAY_ZOOM: f32 = 20.0;
/// Height of the player's figure, lower than the walls.
const PLAYER_HEIGHT: f32 = 1.1;
/// How far a swimmer's figure sinks below the floor.
const SWIM_SINK: f32 = 0.85;
/// How far around the player is kept in sight to begin with, and at most.
const REVEAL_RADIUS: f32 = 2.5;
const MAX_REVEAL_RADIUS: f32 = 6.0;
/// Enemies this near the player are kept in sight as well, with this much room
/// around them.
const ENEMY_NEAR: f32 = 7.0;
const ENEMY_REVEAL: f32 = 1.2;
/// Enemies the preview asks for to begin with.
const PREVIEW_ENEMIES: u32 = 6;
const ENEMY_HEIGHT: f32 = 1.0;
/// Critters the preview asks for to begin with.
const PREVIEW_CRITTERS: u32 = 8;
/// Piles of loose items the preview asks for to begin with.
const PREVIEW_ITEMS: u32 = 40;
/// Most stacks the inventory lists at once.
const LISTED_STACKS: usize = 10;
/// The room kept in sight around a critter or item near the player.
const SMALL_REVEAL: f32 = 0.8;
/// Size of the bar showing what a hurt critter has left.
const SMALL_BAR_WIDTH: f32 = 0.45;
const SMALL_BAR_HEIGHT: f32 = 0.08;
/// Size of the bar showing what a hurt enemy has left.
const BAR_WIDTH: f32 = 0.7;
const BAR_HEIGHT: f32 = 0.11;
/// The height a figure of damage done starts at.
const FLOAT_FROM: f32 = 1.8;
/// Seconds it stays up, and how far it rises meanwhile.
const FLOAT_TIME: f32 = 0.7;
const FLOAT_RISE: f32 = 0.9;
/// How far north of a kill, in tiles, word of the experience for it starts, and
/// how far north of that word of a new level.
const EXPERIENCE_ABOVE: f32 = 0.9;
const LEVEL_ABOVE: f32 = 1.1;
/// Gives enemies their own run of luck, apart from the map's.
const ENEMY_STREAM: u64 = 0x454e_454d_5900_0001;
/// Likewise for critters.
const CRITTER_STREAM: u64 = 0x4352_4954_5445_0001;
/// Likewise for loose items.
const LOOT_STREAM: u64 = 0x4c4f_4f54_0000_0001;
/// Likewise for the visits of traders.
const TRADER_STREAM: u64 = 0x5452_4144_4500_0001;
/// Likewise for what is buried.
const HOARD_STREAM: u64 = 0x484f_4152_4400_0001;
/// And for each level further down, which is a map of its own.
/// Beside what is carried that is better than what is equipped.
const UPGRADE_MARK: &str = "\u{25b2}";

const QUEST_STREAM: u64 = 0x5155_4553_5400_0001;
const DEPTH_STREAM: u64 = 0x4445_4550_4552_0001;
/// How far below the floor the bottom of a chasm shows.
const CHASM_DROP: f32 = 3.0;
/// The pale lip along a chasm's edge, which tells it from the dark beyond the
/// map: how wide it is, and how far its face reaches down into the chasm.
/// How many steps a flight of stairs shows, and how high each is.
const STAIR_STEPS: u32 = 4;
const STAIR_RISE: f32 = 0.16;
const RIM_WIDTH: f32 = 0.14;
const RIM_DROP: f32 = 1.2;
/// How far, in radians, and how fast the player sways while teetering.
const TEETER_LEAN: f32 = 0.22;
const TEETER_WOBBLE_SPEED: f64 = 22.0;
/// Gives what lies in secret rooms its own random stream.
const SECRET_LOOT_STREAM: u64 = 0x5345_4c4f_4f54_0001;
/// Secret rooms the preview starts with.
const PREVIEW_SECRETS: u32 = 2;
/// How near a hidden door a fight gives it away, and how long before it says so
/// again.
const CLUE_REACH: f32 = 2.0;
const CLUE_SECONDS: f32 = 10.0;
/// Planks the test window hands out at a time.
const PLANKS_GIVEN: u32 = 6;
/// Hoards the preview buries to begin with.
const PREVIEW_HOARDS: u32 = 3;
/// Where runs are saved, unless told otherwise.
const SAVE_DIR: &str = "user://saves";
/// Seconds between saves while playing, so that little is lost if the game
/// is cut short rather than closed.
const AUTOSAVE_SECONDS: f64 = 60.0;
/// How much room, along the top of a touchscreen, the two lines of status take,
/// and then the line of word of a trader.
const TOUCH_HUD_HEIGHT: f32 = 72.0;
const TOUCH_NOTICE_HEIGHT: f32 = 34.0;
/// A click this near a trader's middle, in tiles, is a click on them.
const CLICK_ON: f32 = 0.8;
const WALL_COLOR: (f32, f32, f32) = (0.34, 0.31, 0.30);
/// Props the preview asks for to begin with.
const PREVIEW_PROPS: u32 = 16;
/// Height of the slab marking a prop's footprint.
const PLINTH_HEIGHT: f32 = 0.06;
const PROP_KINDS: [PropKind; 4] =
    [PropKind::Pillar, PropKind::Statue, PropKind::Boulder, PropKind::Shelf];

/// One thing the window of test options lets one do: how it shows up there,
/// how to find what it is set to, and how to set it.
struct TestOption {
    entry: Entry,
    read: fn(&MapView) -> f64,
    /// Gets the value as typed or stepped to, and holds it to the limits too.
    write: fn(&mut MapView, f64),
}

/// The furthest a seed goes either way, being as far as a number field can tell
/// one from the next.
const MOST_SEED: i64 = 9_007_199_254_740_991;

/// Everything there is to try out, in the order the window lists it.
fn test_options() -> Vec<TestOption> {
    type Read = fn(&MapView) -> f64;
    type Write = fn(&mut MapView, f64);
    fn number(
        section: &'static str,
        label: &'static str,
        (min, max, step): (f64, f64, f64),
        read: Read,
        write: Write,
    ) -> TestOption {
        let kind = Kind::Number { min, max, step };
        TestOption { entry: Entry { section, label, kind }, read, write }
    }
    fn switch(section: &'static str, label: &'static str, read: Read, write: Write) -> TestOption {
        TestOption { entry: Entry { section, label, kind: Kind::Switch }, read, write }
    }
    fn action(label: &'static str, write: Write) -> TestOption {
        let entry = Entry { section: "", label, kind: Kind::Action };
        TestOption { entry, read: |_| 0.0, write }
    }
    vec![
        number(
            "Map",
            "Seed",
            (-MOST_SEED as f64, MOST_SEED as f64, 1.0),
            |v| v.seed as f64,
            |v, n| v.show_seed((n as i64).clamp(-MOST_SEED, MOST_SEED)),
        ),
        number(
            "Map",
            "Twist noise",
            (0.0, f64::from(MAX_TWIST_NOISE), 10.0),
            |v| f64::from(v.twist_noise),
            |v, n| v.set_twist(n as i64, i64::from(v.twisting_percent)),
        ),
        number(
            "Map",
            "Twisting corridors, %",
            (0.0, 100.0, 10.0),
            |v| f64::from(v.twisting_percent),
            |v, n| v.set_twist(i64::from(v.twist_noise), n as i64),
        ),
        number(
            "Map",
            "Wider pockets kept, %",
            (0.0, 100.0, 10.0),
            |v| f64::from(v.pocket_percent),
            |v, n| v.set_pockets(n as i64),
        ),
        switch(
            "Water and rock",
            "River",
            |v| f64::from(u8::from(v.river_percent > 0)),
            |v, n| v.set_river(if n != 0.0 { 100 } else { 0 }, i64::from(v.river_width)),
        ),
        number(
            "Water and rock",
            "River width",
            (1.0, f64::from(MAX_RIVER_WIDTH), 1.0),
            |v| f64::from(v.river_width),
            |v, n| v.set_river(i64::from(v.river_percent), n as i64),
        ),
        switch(
            "Water and rock",
            "Chasm",
            |v| f64::from(u8::from(v.chasm_percent > 0)),
            |v, n| v.set_chasm(if n != 0.0 { 100 } else { 0 }, i64::from(v.chasm_width)),
        ),
        number(
            "Water and rock",
            "Chasm width",
            (1.0, f64::from(MAX_CHASM_WIDTH), 1.0),
            |v| f64::from(v.chasm_width),
            |v, n| v.set_chasm(i64::from(v.chasm_percent), n as i64),
        ),
        number(
            "Water and rock",
            "Collapses asked",
            (0.0, f64::from(MAX_PREVIEW_COLLAPSES), 1.0),
            |v| f64::from(v.collapse_count),
            |v, n| v.set_collapses(n as i64, v.may_cut_off),
        ),
        switch(
            "Water and rock",
            "Collapses may cut off",
            |v| f64::from(u8::from(v.may_cut_off)),
            |v, n| v.set_collapses(i64::from(v.collapse_count), n != 0.0),
        ),
        number(
            "Things about",
            "Secret rooms",
            (0.0, f64::from(MAX_SECRETS), 1.0),
            |v| f64::from(v.secret_rooms),
            |v, n| v.set_secrets(n as i64),
        ),
        number(
            "Things about",
            "Props",
            (0.0, f64::from(MAX_PROPS), 4.0),
            |v| f64::from(v.prop_count),
            |v, n| v.set_props(n as i64),
        ),
        number(
            "Things about",
            "Enemies",
            (0.0, f64::from(MAX_ENEMIES), 2.0),
            |v| f64::from(v.enemy_count),
            |v, n| v.set_enemies(n as i64),
        ),
        number(
            "Things about",
            "Critters",
            (0.0, f64::from(MAX_CRITTERS), 2.0),
            |v| f64::from(v.critter_count),
            |v, n| v.set_critters(n as i64),
        ),
        number(
            "Things about",
            "Piles of loose items",
            (0.0, f64::from(MAX_SCATTERED), 10.0),
            |v| f64::from(v.item_count),
            |v, n| v.set_loose_items(n as i64),
        ),
        number(
            "Things about",
            "Hidden treasures",
            (0.0, f64::from(MAX_HOARDS), 1.0),
            |v| f64::from(v.hoard_count),
            |v, n| v.set_hoards(n as i64),
        ),
        number(
            "You",
            "Strength",
            (1.0, f64::from(MAX_STRENGTH), 5.0),
            |v| f64::from(v.player_strength),
            |v, n| v.set_strength(n as i64),
        ),
        number(
            "You",
            "Swimming skill",
            (0.0, f64::from(MAX_SWIMMING), 1.0),
            |v| v.player_swimming() as f64,
            |v, n| v.set_swimming(n as i64),
        ),
        number(
            "You",
            "See-through radius",
            (0.0, f64::from(MAX_REVEAL_RADIUS), 0.5),
            |v| f64::from(v.reveal_radius),
            |v, n| v.set_reveal(n as f32),
        ),
        switch(
            "You",
            "Touch controls",
            |v| f64::from(u8::from(v.touch.as_ref().is_some_and(TouchControls::is_enabled))),
            |v, n| v.set_touch_controls(n != 0.0),
        ),
        number(
            "You",
            "Pretend camera at left, px",
            (0.0, 400.0, 20.0),
            |v| f64::from(v.pretend_notch),
            |v, n| v.set_pretend_notch(n as f32),
        ),
        action("Next seed", |v, _| {
            v.show_seed(v.seed.saturating_add(1).min(MOST_SEED));
        }),
        action("Previous seed", |v, _| {
            v.show_seed(v.seed.saturating_sub(1).max(-MOST_SEED));
        }),
        action("Start over", |v, _| v.respawn()),
        action("Call a trader", |v, _| {
            v.summon_trader();
        }),
        action("Send the trader off", |v, _| {
            v.dismiss_trader();
        }),
        action("Collapse near you, warned", |v, _| v.collapse_near_player(DEFAULT_WARNING_MS)),
        action("Collapse near you, a trap", |v, _| v.collapse_near_player(0)),
        action("River bursts in, warned", |v, _| {
            v.threaten_river(i64::from(DEFAULT_FLOOD_WARNING_MS));
        }),
        action("Show where treasure lies", |v, _| {
            v.show_all_treasure();
        }),
        action("Give me a treasure map", |v, _| {
            v.give_treasure_map();
        }),
        action("Give me planks", |v, _| {
            v.give_planks(i64::from(PLANKS_GIVEN));
        }),
        action("Get better at searching", |v, _| {
            v.raise_search();
        }),
        action("Give me a fishing rod", |v, _| {
            v.give_fishing_rod();
        }),
        action("Fall to the next depth", |v, _| {
            v.fall();
        }),
        action("Fit the whole map", |v, _| v.fit_view()),
        action("Follow the player", |v, _| v.follow_player()),
    ]
}

/// Shows one map and the player on it. One tile is one unit; map `x`/`y` run
/// along world X/Z.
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
    /// Chance, out of 100, for a map to have a chasm across it.
    #[export]
    chasm_percent: u32,
    #[export]
    chasm_width: i32,
    /// How many secret rooms each map is to hide.
    #[export]
    secret_rooms: u32,
    /// How far along a search under way is, in percent.
    searching: Option<u32>,
    /// Seconds until a fight near a hidden door gives it away again.
    clue_wait: f32,
    /// How many levels down the player is, from 0 at the top. Each is a map
    /// of its own, made from the seed and this.
    depth: u32,
    /// The other levels of the run that have been visited, by depth.
    levels: BTreeMap<u32, Level>,
    /// The errand of the level the player is on, and what shows of it.
    quest: Option<Quest>,
    quest_figures: Option<Gd<Node3D>>,
    /// How far the player is through the wait for a bite, in percent, while
    /// fishing.
    fishing: Option<u32>,
    /// Whether the player is teetering at a chasm's edge.
    teetering: bool,
    /// A way to walk as if keys were held, for scripts, which cannot press
    /// keys that a window out of focus will heed.
    held_heading: (f32, f32),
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
    /// How far around the player walls are cut away to keep things in sight;
    /// zero turns that off.
    #[export]
    reveal_radius: f32,
    /// How many large props to try for.
    #[export]
    prop_count: u32,
    /// How many enemies to try for.
    #[export]
    enemy_count: u32,
    /// The player's strength.
    #[export]
    player_strength: u32,
    /// How many critters to try for.
    #[export]
    critter_count: u32,
    /// How many piles of loose items to try for.
    #[export]
    item_count: u32,
    /// Whether the run is saved, and earlier ones offered at the start. Off
    /// for trying things out without touching the player's saves; it must be
    /// set before the view enters the tree.
    #[export]
    saving: bool,
    /// The folder saves go in, as a Godot path.
    #[export]
    save_folder: GString,
    /// The file this run is saved to, once it has been saved or was loaded.
    save_path: Option<PathBuf>,
    /// The runs offered at the start, in the order shown, and the window
    /// offering them.
    saved_runs: Vec<PathBuf>,
    load_window: Option<LoadWindow>,
    /// Seconds since the run was last saved.
    since_save: f64,

    /// The map on screen, including any digging done to it.
    map: Option<Map>,
    player: Option<Player>,
    /// The player's figure.
    avatar: Option<Gd<MeshInstance3D>>,
    /// What the walls are made of, so that they can be seen through.
    wall_material: Option<Gd<ShaderMaterial>>,
    /// For walls that stay solid: the same stuff, never told to cut anything,
    /// so that the two look alike.
    solid_wall_material: Option<Gd<ShaderMaterial>>,
    /// Likewise for each kind of prop.
    prop_materials: Vec<(PropKind, Gd<ShaderMaterial>)>,
    horde: Horde,
    /// A figure for each enemy, in the horde's order.
    enemy_figures: Vec<Figure>,
    /// Paint for wandering and for chasing enemies.
    enemy_paint: Option<[Gd<StandardMaterial3D>; 2]>,
    flock: Flock,
    /// A figure for each critter, in the flock's order.
    critter_figures: Vec<CritterFigure>,
    /// Paint for calm, bolting and winded critters.
    critter_paint: Option<[Gd<StandardMaterial3D>; 3]>,
    ground: Ground,
    /// A figure for each pile of items, in the ground's order, with the height
    /// of its middle.
    item_figures: Vec<(Gd<MeshInstance3D>, f32)>,
    /// The list of what the player carries.
    inventory_panel: Option<Gd<Label>>,
    inventory_open: bool,
    /// The row picked out in the inventory: first the places for equipment, then
    /// the stacks.
    selected: usize,
    /// Whether the left mouse button went down on something to dig, and so
    /// keeps digging for as long as it is held.
    digging: bool,
    /// Where the pointer was last seen, in the view's own coordinates.
    pointer: Vector2,
    /// What is buried on the map, and the marks on the ground that show it and
    /// where digging has been.
    hoards: Hoards,
    hoard_count: u32,
    hoard_marks: Vec<Gd<Node3D>>,
    /// The trader who now and then comes by.
    visits: Visits,
    trader_figure: Option<Gd<Node3D>>,
    trade_window: Option<TradeWindow>,
    /// The window of test options, and what each of its entries reads and does.
    test_window: Option<TestWindow>,
    test_options: Vec<TestOption>,
    /// The on-screen controls for a touchscreen.
    touch: Option<TouchControls>,
    /// How much of the left edge to pretend a camera covers, in pixels, for
    /// trying out what is done about one where there is none.
    pretend_notch: f32,
    /// What the text on screen was last put out for.
    hud_made_for: Option<(bool, Insets)>,
    /// Word of a trader being about, shown at all times while one is.
    notice: Option<Gd<Label>>,
    /// A ring on the floor marking how far the player's blows land.
    reach_ring: Option<Gd<MeshInstance3D>>,
    /// Whether the player is trying to strike.
    attacking: bool,
    /// Texts, such as damage done, still on their way up.
    floaters: Vec<Floater>,
    /// The player's hit points, shown at all times.
    status: Option<Gd<Label>>,
    /// Whether the camera stays on the player.
    following: bool,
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
            // Likewise with a chasm.
            chasm_percent: 100,
            chasm_width: defaults.chasm.width,
            secret_rooms: PREVIEW_SECRETS,
            searching: None,
            clue_wait: 0.0,
            depth: 0,
            levels: BTreeMap::new(),
            quest: None,
            quest_figures: None,
            fishing: None,
            held_heading: (0.0, 0.0),
            teetering: false,
            wet_margin: defaults.river.wet_margin,
            collapse_count: 4,
            collapse_depth: defaults.collapses.depth,
            rubble_effort: defaults.collapses.effort,
            may_cut_off: defaults.collapses.may_cut_off,
            reveal_radius: REVEAL_RADIUS,
            prop_count: PREVIEW_PROPS,
            enemy_count: PREVIEW_ENEMIES,
            player_strength: PLAYER_STRENGTH,
            horde: Horde::default(),
            enemy_figures: Vec::new(),
            enemy_paint: None,
            critter_count: PREVIEW_CRITTERS,
            flock: Flock::default(),
            critter_figures: Vec::new(),
            critter_paint: None,
            item_count: PREVIEW_ITEMS,
            saving: true,
            save_folder: SAVE_DIR.into(),
            save_path: None,
            saved_runs: Vec::new(),
            load_window: None,
            since_save: 0.0,
            ground: Ground::default(),
            item_figures: Vec::new(),
            inventory_panel: None,
            inventory_open: false,
            selected: 0,
            digging: false,
            pointer: Vector2::ZERO,
            visits: Visits::new(0),
            trader_figure: None,
            trade_window: None,
            test_window: None,
            test_options: test_options(),
            hoards: Hoards::default(),
            hoard_count: PREVIEW_HOARDS,
            hoard_marks: Vec::new(),
            touch: None,
            pretend_notch: 0.0,
            hud_made_for: None,
            notice: None,
            reach_ring: None,
            attacking: false,
            floaters: Vec::new(),
            status: None,
            map: None,
            player: None,
            avatar: None,
            wall_material: None,
            solid_wall_material: None,
            prop_materials: Vec::new(),
            following: true,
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
            zoom: PLAY_ZOOM,
            base,
        }
    }

    fn ready(&mut self) {
        self.add_lighting();
        self.add_camera();
        self.add_label();
        self.add_inventory_panel();
        self.add_trader_figure();
        self.add_trade_window();
        self.add_test_window();
        self.add_touch();
        self.add_avatar();
        self.add_reach_ring();
        self.enemy_paint = Some([(0.55, 0.14, 0.12), (1.0, 0.16, 0.06)].map(figure_paint));
        self.critter_paint = Some(
            [(0.55, 0.76, 0.36), (0.88, 1.0, 0.68), (0.34, 0.47, 0.25)].map(figure_paint),
        );
        self.add_cutaways();
        self.show_seed(self.seed);
        self.offer_runs();
    }

    fn on_notification(&mut self, what: Node3DNotification) {
        // Closing the window, or a phone putting the game aside, which may
        // be the last it hears before being stopped.
        if matches!(
            what,
            Node3DNotification::WM_CLOSE_REQUEST
                | Node3DNotification::WM_GO_BACK_REQUEST
                | Node3DNotification::APPLICATION_PAUSED
        ) {
            self.save_run();
        }
    }

    fn process(&mut self, delta: f64) {
        // Nothing goes on until it is settled which run this is.
        if self.load_window.is_some() {
            self.pick_run();
            return;
        }
        self.apply_test_requests();
        let input = Input::singleton();
        let axis = |negative: bool, positive: bool| {
            f32::from(u8::from(positive)) - f32::from(u8::from(negative))
        };
        // Keys typed into a number field are not for the game.
        let typing = self.test_window.as_ref().is_some_and(TestWindow::is_typing);
        let keys = |key: Key| !typing && input.is_key_pressed(key);
        // Walking goes by where the keys are, whatever the keyboard layout.
        let walking = |key: Key| !typing && input.is_physical_key_pressed(key);
        let x = axis(walking(Key::A), walking(Key::D));
        let z = axis(walking(Key::W), walking(Key::S));
        self.arrange_touch();
        // The stick adds to the keys, which is as good as nothing when only
        // one of them is in use.
        let (stick_x, stick_z) = self.touch.as_ref().map_or((0.0, 0.0), TouchControls::walk);
        let heading = (x + stick_x + self.held_heading.0, z + stick_z + self.held_heading.1);
        let x = axis(keys(Key::LEFT), keys(Key::RIGHT));
        let z = axis(keys(Key::UP), keys(Key::DOWN));
        // The arrows have other work while the inventory or trading is open.
        let x = if self.trading() { 0.0 } else { x };
        let z = if self.choosing() || self.trading() { 0.0 } else { z };
        if x != 0.0 || z != 0.0 {
            // Panning lets go of the player.
            self.following = false;
            self.focus += Vector3::new(x, 0.0, z) * (self.zoom * delta as f32);
        }
        self.pass_time(delta);
        self.attacking = input.is_mouse_button_pressed(MouseButton::RIGHT)
            || self.touch.as_ref().is_some_and(TouchControls::attacking);
        // Two fingers on the world are for pinching, not for digging.
        if self.touch.as_ref().is_some_and(|touch| touch.fingers_on_world() >= 2) {
            self.digging = false;
        }
        // Walking at a chasm's edge has the player teeter, and then go over.
        let edge = match (self.player.as_mut(), self.map.as_ref()) {
            (Some(player), Some(map)) => {
                player.press_at_edge(map, heading.0, heading.1, delta as f32)
            }
            _ => Edge::Safe,
        };
        self.teeter(edge);
        // The others take part in the player's walking, being in the way of it.
        let (mut blows, mut pickups, mut changed) = (Vec::new(), Vec::new(), false);
        // The level the player climbed to this frame, if they did.
        let mut climbed = None;
        // How well the player swam and whether they were exhausted, before.
        let mut swimming = None;
        if let (Some(player), Some(map)) = (self.player.as_mut(), self.map.as_ref()) {
            let delta = delta as f32;
            player.rest(delta);
            swimming = Some((player.swimming(), player.is_exhausted()));
            let trader = self.visits.trader();
            self.horde.update_around(map, player, &mut self.flock, trader, heading, delta);
            let level = player.level();
            blows = self.horde.fight_with(map, player, &mut self.flock, self.attacking, delta);
            climbed = Some(player.level()).filter(|&now| now > level);
            for remains in self.flock.take_remains() {
                self.ground.put(remains);
                changed = true;
            }
            pickups = self.ground.collect(map, player);
        }
        self.show_exertion(swimming);
        let stairs = match (self.player.as_mut(), self.map.as_ref()) {
            (Some(player), Some(map)) => player.step_on_stairs(map),
            _ => None,
        };
        if let Some(way) = stairs {
            // What happened this frame belongs to the level being left.
            self.show_blows(&blows);
            self.show_experience(&blows, climbed);
            self.show_pickups(&pickups);
            if changed || pickups.iter().any(|pickup| pickup.taken > 0) {
                self.sync_items();
            }
            self.climb(way);
            return;
        }
        let still = heading == (0.0, 0.0) && !self.attacking;
        self.go_fishing(still, delta as f32);
        self.go_seeking(heading, still, !blows.is_empty(), delta as f32);
        self.keep_digging();
        self.animate_floaters(delta as f32);
        self.show_blows(&blows);
        self.show_experience(&blows, climbed);
        if changed || pickups.iter().any(|pickup| pickup.taken > 0) {
            self.sync_items();
        }
        self.show_pickups(&pickups);
        self.run_errand();
        self.pass_visits(delta as f32);
        self.pass_trading(delta as f32);
        self.place_figures();
        self.place_camera();
        self.keep_saving(delta);
    }

    /// The mouse over the trade window, which gets it before anything else.
    fn input(&mut self, event: Gd<InputEvent>) {
        // The window of saved runs takes what it is given as any window does.
        if self.load_window.is_some() {
            return;
        }
        if self.touch_event(&event) {
            return;
        }
        if let Ok(mouse) = event.clone().try_cast::<InputEventMouse>() {
            self.pointer = mouse.get_position();
        }
        let Some(window) = self.trade_window.as_mut().filter(|window| window.is_open()) else {
            return;
        };
        let button = match event.try_cast::<InputEventMouseButton>() {
            Ok(button) => button,
            Err(other) => {
                if let Ok(motion) = other.try_cast::<InputEventMouseMotion>() {
                    window.motion(motion.get_position());
                }
                return;
            }
        };
        let at = button.get_position();
        let pressed = button.is_pressed();
        if button.get_button_index() == MouseButton::LEFT && !pressed {
            window.release();
            return;
        }
        if !window.covers(at) {
            return;
        }
        match button.get_button_index() {
            MouseButton::LEFT => window.press(at, button.is_shift_pressed()),
            MouseButton::WHEEL_UP if pressed => window.wheel(at, false),
            MouseButton::WHEEL_DOWN if pressed => window.wheel(at, true),
            _ => {}
        }
        if let Some(mut viewport) = self.base().get_viewport() {
            viewport.set_input_as_handled();
        }
        self.place_figures();
    }

    fn unhandled_input(&mut self, event: Gd<InputEvent>) {
        let event = match event.try_cast::<InputEventKey>() {
            Ok(key) => {
                if key.is_pressed() && !key.is_echo() {
                    self.press_key(key.get_keycode(), key.is_shift_pressed());
                }
                return;
            }
            Err(other) => other,
        };
        if let Ok(button) = event.try_cast::<InputEventMouseButton>()
            && button.is_pressed()
        {
            match button.get_button_index() {
                MouseButton::LEFT => self.click_world(button.get_position()),
                MouseButton::WHEEL_UP => self.scale_zoom(1.0 / 1.15),
                MouseButton::WHEEL_DOWN => self.scale_zoom(1.15),
                _ => {}
            }
        }
    }
}

impl MapView {
    /// Acts on a key going down, which is either a trade window's or the
    /// inventory's to deal with, or else the game's own.
    fn press_key(&mut self, key: Key, shift: bool) {
        if let Some(window) = self.load_window.as_mut() {
            // Closing the window starts a new run.
            if key == Key::ESCAPE {
                window.close();
                self.choose_run(Choice::New);
            }
            return;
        }
        // The dead have only the one thing to ask for.
        let dead = self.player.as_ref().is_some_and(|player| !player.is_alive());
        if dead && matches!(key, Key::ENTER | Key::KP_ENTER) {
            self.respawn();
            return;
        }
        if self.trade_key(key, shift) {
            return;
        }
        if self.choosing() && self.inventory_key(key, shift) {
            return;
        }
        match key {
            Key::I => self.toggle_inventory(),
            Key::O => {
                self.toggle_trade();
            }
            Key::F => self.fit_view(),
            Key::P => self.follow_player(),
            Key::E => {
                self.search();
            }
            Key::F1 => self.toggle_test_window(),
            Key::TAB => self.toggle_help(),
            Key::ESCAPE => self.close_window(),
            _ => {}
        }
    }

    /// A click, or a finger, on the world: the trader if they are there, or
    /// else rubble to dig, for as long as it is held.
    fn click_world(&mut self, at: Vector2) {
        // A click on the world is a click away from any number being typed.
        if let Some(window) = self.test_window.as_mut() {
            window.stop_typing();
        }
        if self.trader_under(at) {
            self.open_trade();
        } else {
            self.digging = true;
            self.dig_under(at, false);
        }
    }

    /// Lets the on-screen controls have an event, if it is theirs. True if
    /// they did, and nothing else should.
    fn touch_event(&mut self, event: &Gd<InputEvent>) -> bool {
        let Some(touch) = self.touch.as_mut() else {
            return false;
        };
        let outcome = touch.event(event);
        for pad in touch.take_commands() {
            self.press_pad(pad);
        }
        let taken = match outcome {
            Outcome::Ignored => false,
            Outcome::Taken | Outcome::WorldRelease => true,
            Outcome::WorldPress(at) => {
                self.pointer = at;
                self.click_world(at);
                true
            }
            Outcome::WorldDrag(at) => {
                self.pointer = at;
                true
            }
            Outcome::Zoom(factor) => {
                self.scale_zoom(1.0 / factor.max(0.1));
                true
            }
        };
        if taken && let Some(mut viewport) = self.base().get_viewport() {
            viewport.set_input_as_handled();
        }
        taken
    }

    /// What a button on the touchscreen does, which is much what a key does.
    fn press_pad(&mut self, pad: Pad) {
        match pad {
            Pad::Attack => {}
            Pad::Pack => self.press_key(Key::I, false),
            Pad::Trade => self.press_key(Key::O, false),
            Pad::Follow => self.press_key(Key::P, false),
            Pad::Fit => self.press_key(Key::F, false),
            Pad::Help => self.press_key(Key::TAB, false),
            Pad::Test => self.press_key(Key::F1, false),
            Pad::Close => self.press_key(Key::ESCAPE, false),
            Pad::Up => self.press_key(Key::UP, false),
            Pad::Down => self.press_key(Key::DOWN, false),
            Pad::Use => self.press_key(Key::ENTER, false),
            Pad::Drop => self.press_key(Key::DELETE, false),
            Pad::Search => self.press_key(Key::E, false),
            Pad::Again => self.press_key(Key::ENTER, false),
            Pad::ZoomIn => self.scale_zoom(1.0 / 1.4),
            Pad::ZoomOut => self.scale_zoom(1.4),
        }
    }

    /// What the touchscreen has on show for what is going on.
    fn touch_mode(&self) -> Mode {
        if self.trading() || self.test_window.as_ref().is_some_and(TestWindow::is_open) {
            Mode::Window
        } else if self.player.as_ref().is_some_and(|player| !player.is_alive()) {
            Mode::Dead
        } else if self.inventory_open {
            Mode::Pack
        } else {
            Mode::Play
        }
    }

    /// The edges of the screen that are not to be used, such as where a camera
    /// is, in the units the interface is drawn in.
    fn unusable_edges(&self, canvas: Vector2) -> Insets {
        if !Os::singleton().has_feature("mobile") {
            return Insets { left: self.pretend_notch, ..Insets::default() };
        }
        let display = DisplayServer::singleton();
        let safe = display.get_display_safe_area();
        let window = display.window_get_size();
        Insets::from_safe_area(
            PadRect::new(safe.position.x as f32, safe.position.y as f32, safe.size.x as f32, safe.size.y as f32),
            (window.x as f32, window.y as f32),
            (canvas.x, canvas.y),
        )
    }

    /// Keeps the on-screen controls, and the text along the edges, in the part
    /// of the screen that can be used.
    fn arrange_touch(&mut self) {
        let canvas = self
            .base()
            .get_viewport()
            .map_or(Vector2::new(1280.0, 720.0), |viewport| viewport.get_visible_rect().size);
        let insets = self.unusable_edges(canvas);
        let mode = self.touch_mode();
        let touching = self.touch.as_ref().is_some_and(TouchControls::is_enabled);
        if let Some(touch) = self.touch.as_mut() {
            touch.arrange(canvas, insets, mode);
        }
        if self.hud_made_for == Some((touching, insets)) {
            return;
        }
        self.hud_made_for = Some((touching, insets));
        godot_print!("Screen {canvas}, edges left alone {insets:?}");
        // With a touchscreen the bottom is for the thumbs, so the status, and
        // the word of a trader beneath it, go along the top instead, and the
        // help beneath them.
        let left = 12.0 + insets.left;
        if let Some(label) = self.label.as_mut() {
            let down = if touching { TOUCH_HUD_HEIGHT + TOUCH_NOTICE_HEIGHT } else { 0.0 };
            label.set_position(Vector2::new(left, 8.0 + insets.top + down));
        }
        if let Some(status) = self.status.as_mut() {
            if touching {
                status.set_anchors_and_offsets_preset(LayoutPreset::TOP_LEFT);
                status.set_v_grow_direction(GrowDirection::END);
                status.set_offset(Side::TOP, 8.0 + insets.top);
            } else {
                status.set_anchors_and_offsets_preset(LayoutPreset::BOTTOM_LEFT);
                status.set_v_grow_direction(GrowDirection::BEGIN);
                status.set_offset(Side::BOTTOM, -10.0 - insets.bottom);
            }
            status.set_offset(Side::LEFT, left);
        }
        if let Some(notice) = self.notice.as_mut() {
            if touching {
                notice.set_anchors_and_offsets_preset(LayoutPreset::TOP_LEFT);
                notice.set_v_grow_direction(GrowDirection::END);
                notice.set_offset(Side::TOP, 8.0 + insets.top + TOUCH_HUD_HEIGHT);
            } else {
                notice.set_anchors_and_offsets_preset(LayoutPreset::BOTTOM_LEFT);
                notice.set_v_grow_direction(GrowDirection::BEGIN);
                notice.set_offset(Side::BOTTOM, -90.0 - insets.bottom);
            }
            notice.set_offset(Side::LEFT, left);
        }
        if let Some(panel) = self.inventory_panel.as_mut() {
            panel.set_offset(Side::RIGHT, -10.0 - insets.right);
            panel.set_offset(Side::TOP, 8.0 + insets.top);
        }
    }

    fn add_touch(&mut self) {
        let on_a_phone = Os::singleton().has_feature("mobile");
        let controls = TouchControls::new(on_a_phone);
        self.base_mut().add_child(controls.layer());
        self.touch = Some(controls);
        // The keys the help tells of are no use there.
        if on_a_phone && let Some(label) = self.label.as_mut() {
            label.set_visible(false);
        }
    }
}

#[godot_api]
impl MapView {
    /// Generates and shows the map for `seed`, with the player at its way in.
    /// A view of the whole map is fitted to the new one.
    #[func]
    pub fn show_seed(&mut self, seed: i64) {
        self.seed = seed;
        self.depth = 0;
        self.player = None;
        self.rebuild();
        if self.following {
            self.place_camera();
        } else {
            self.fit_view();
        }
    }

    /// Turns the on-screen controls for a touchscreen on or off. They start on
    /// where there is a touchscreen to speak of, as on a phone.
    #[func]
    pub fn set_touch_controls(&mut self, on: bool) {
        if let Some(touch) = self.touch.as_mut() {
            touch.set_enabled(on);
        }
        self.hud_made_for = None;
        self.arrange_touch();
    }

    /// Pretends the left edge of the screen is covered by a camera for this
    /// many pixels, to see what is done about it. A phone's own report of what
    /// is covered is used there instead.
    #[func]
    pub fn set_pretend_notch(&mut self, pixels: f32) {
        self.pretend_notch = pixels.clamp(0.0, 400.0);
        self.arrange_touch();
    }

    /// Changes how far around the player walls are cut away, clamped to
    /// 0 (not at all) to [MAX_REVEAL_RADIUS].
    #[func]
    pub fn set_reveal(&mut self, radius: f32) {
        self.reveal_radius = radius.clamp(0.0, MAX_REVEAL_RADIUS);
        self.place_figures();
        self.draw(); // for the help text
    }

    /// Where the player is, in tiles.
    #[func]
    pub fn player_position(&self) -> Vector2 {
        self.player.as_ref().map_or(Vector2::ZERO, |player| {
            let (x, y) = player.position();
            Vector2::new(x, y)
        })
    }

    /// Moves the player to the middle of tile `x`, `y`. False, leaving them
    /// where they were, if it cannot be stood on.
    #[func]
    pub fn place_player(&mut self, x: i32, y: i32) -> bool {
        let pos = TilePos::new(x, y);
        let open = self.map.as_ref().is_some_and(|map| map.is_passable(pos));
        if open {
            let mut player = self.player.take().unwrap_or_else(|| Player::at(pos));
            player.move_to(pos);
            player.set_strength(self.player_strength);
            self.player = Some(player);
            self.place_figures();
            self.place_camera();
        }
        open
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

    /// Changes the chance of a chasm and its width, and redraws the map.
    #[func]
    pub fn set_chasm(&mut self, percent: i64, width: i64) {
        self.chasm_percent = percent.clamp(0, 100) as u32;
        self.chasm_width = width.clamp(1, i64::from(MAX_CHASM_WIDTH)) as i32;
        self.rebuild();
    }

    /// Sets how many secret rooms each map hides, and makes the map afresh.
    #[func]
    pub fn set_secrets(&mut self, count: i64) {
        self.secret_rooms = count.clamp(0, i64::from(MAX_SECRETS)) as u32;
        self.rebuild();
    }

    /// One tile of the door of each secret room still hidden.
    #[func]
    pub fn secret_doors(&self) -> Array<Vector2i> {
        let Some(map) = self.map.as_ref() else {
            return Array::new();
        };
        map.secrets()
            .iter()
            .filter(|secret| !secret.is_found())
            .filter_map(|secret| secret.door().first())
            .map(|pos| Vector2i::new(pos.x, pos.y))
            .collect()
    }

    /// Has the player start searching around them. Returns whether they did.
    #[func]
    pub fn search(&mut self) -> bool {
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        let at = player.position();
        let tired = !player.begin_search();
        if tired && self.searching.is_none() && player.is_alive() {
            self.float(at, "too tired to search", Color::from_rgb(0.85, 0.85, 0.85), 56);
        }
        !tired
    }

    #[func]
    pub fn search_percent(&self) -> f32 {
        self.player.as_ref().map_or(0.0, |player| player.search().percent())
    }

    /// Ranks the player's searching up, for testing.
    #[func]
    pub fn raise_search(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.learn_search();
        }
        self.place_figures();
    }

    /// The chasm tiles not yet bridged.
    #[func]
    pub fn chasm_positions(&self) -> Array<Vector2i> {
        let Some(map) = self.map.as_ref() else {
            return Array::new();
        };
        map.covers()
            .filter(|&(_, cover)| cover == Cover::Chasm)
            .map(|(pos, _)| Vector2i::new(pos.x, pos.y))
            .collect()
    }

    /// Has the player lay a plank on the chasm at tile `x`, `y`. False if no
    /// plank went down.
    #[func]
    pub fn lay_plank(&mut self, x: i32, y: i32) -> bool {
        matches!(self.lay_plank_at(TilePos::new(x, y), false), Laid::Plank { .. } | Laid::Bridged)
    }

    /// Puts up to `count` planks in the player's pack; returns how many fit.
    #[func]
    pub fn give_planks(&mut self, count: i64) -> i64 {
        let count = count.clamp(0, 1_000) as u32;
        let taken = self.player.as_mut().map_or(0, |player| player.pick_up(&PLANK, count));
        self.place_figures();
        i64::from(taken)
    }

    /// Puts a fishing rod in the player's pack. False if there was no room.
    #[func]
    pub fn give_fishing_rod(&mut self) -> bool {
        let taken = self.player.as_mut().is_some_and(|player| player.pick_up(&FISHING_ROD, 1) == 1);
        self.place_figures();
        taken
    }

    /// Has the player fall into a chasm, wherever they are. False if they
    /// were dead already.
    #[func]
    pub fn fall(&mut self) -> bool {
        if !self.player.as_ref().is_some_and(Player::is_alive) {
            return false;
        }
        self.fall_into_chasm();
        true
    }

    /// Has the player walk towards `dx`, `dy` as if keys were held, until
    /// told to stop with zeros. For scripts.
    #[func]
    pub fn hold_heading(&mut self, dx: f32, dy: f32) {
        let finite = |n: f32| if n.is_finite() { n.clamp(-1.0, 1.0) } else { 0.0 };
        self.held_heading = (finite(dx), finite(dy));
    }

    /// Whether the player is teetering at a chasm's edge.
    #[func]
    pub fn is_teetering(&self) -> bool {
        self.teetering
    }

    /// Where the way up is, if there is one.
    #[func]
    pub fn stairs_up(&self) -> Array<Vector2i> {
        self.map.as_ref().and_then(Map::stairs_up).map(|p| Vector2i::new(p.x, p.y)).into_iter().collect()
    }

    /// Where the way down is, if there is one.
    #[func]
    pub fn stairs_down(&self) -> Array<Vector2i> {
        self.map.as_ref().and_then(Map::stairs_down).map(|p| Vector2i::new(p.x, p.y)).into_iter().collect()
    }

    /// The errand of this level in a line, or nothing.
    #[func]
    pub fn quest_line(&self) -> GString {
        self.quest.as_ref().map_or(String::new(), Quest::describe).as_str().into()
    }

    /// Where the errand has business: what still lies about and then who takes
    /// it, or what opens the way down.
    #[func]
    pub fn quest_spots(&self) -> Array<Vector2i> {
        let spots: Vec<TilePos> = match self.quest.as_ref().map(Quest::errand) {
            Some(Errand::Gather { lying, at, .. }) => lying.iter().copied().chain([*at]).collect(),
            Some(Errand::Unbar { at, done: false, .. }) => vec![*at],
            _ => Vec::new(),
        };
        spots.into_iter().map(|p| Vector2i::new(p.x, p.y)).collect()
    }

    /// How many levels down the player is, from 0 at the top.
    #[func]
    pub fn depth(&self) -> i64 {
        i64::from(self.depth)
    }

    /// How far the player is through the wait for a bite, in percent, or -1
    /// if not fishing.
    #[func]
    pub fn fishing_progress(&self) -> i64 {
        self.fishing.map_or(-1, i64::from)
    }

    /// Changes the collapses asked for and redraws the same map, keeping the
    /// view where it is. Any digging done is undone.
    #[func]
    pub fn set_collapses(&mut self, count: i64, may_cut_off: bool) {
        self.collapse_count = count.clamp(0, i64::from(MAX_PREVIEW_COLLAPSES)) as u32;
        self.may_cut_off = may_cut_off;
        self.rebuild();
    }

    /// Changes the props asked for and redraws the same map, keeping the view
    /// where it is. Any digging done is undone.
    #[func]
    pub fn set_props(&mut self, count: i64) {
        self.prop_count = count.clamp(0, i64::from(MAX_PROPS)) as u32;
        self.rebuild();
    }

    /// The tiles props stand on, as `(x, y)` pairs.
    #[func]
    pub fn prop_positions(&self) -> Array<Vector2i> {
        self.map
            .iter()
            .flat_map(|map| map.props())
            .flat_map(Prop::tiles)
            .map(|pos| Vector2i::new(pos.x, pos.y))
            .collect()
    }

    /// Changes the enemies asked for and puts them on the map afresh.
    #[func]
    pub fn set_enemies(&mut self, count: i64) {
        self.enemy_count = count.clamp(0, i64::from(MAX_ENEMIES)) as u32;
        self.spawn_enemies();
        self.draw(); // for the help text
    }

    /// Where the enemies are, in tiles.
    #[func]
    pub fn enemy_positions(&self) -> Array<Vector2> {
        self.horde
            .enemies()
            .iter()
            .map(|enemy| {
                let (x, y) = enemy.position();
                Vector2::new(x, y)
            })
            .collect()
    }

    /// How many enemies are giving chase.
    #[func]
    pub fn chasing_count(&self) -> i64 {
        let chasing = self.horde.enemies().iter().filter(|enemy| enemy.mood() == Mood::Chasing);
        chasing.count() as i64
    }

    /// Moves enemy number `index` to the middle of tile `x`, `y`. False if there
    /// is no such enemy or the tile cannot be stood on.
    #[func]
    pub fn place_enemy(&mut self, index: i64, x: i32, y: i32) -> bool {
        let (Some(map), Ok(index)) = (self.map.as_ref(), usize::try_from(index)) else {
            return false;
        };
        let moved = self.horde.place(map, index, TilePos::new(x, y));
        self.place_figures();
        moved
    }

    /// Changes the player's strength, clamped to 1 to [MAX_STRENGTH].
    #[func]
    pub fn set_strength(&mut self, strength: i64) {
        self.player_strength = strength.clamp(1, i64::from(MAX_STRENGTH)) as u32;
        if let Some(player) = self.player.as_mut() {
            player.set_strength(self.player_strength);
        }
        self.place_figures();
        self.draw(); // for the help text
    }

    /// The strength of each enemy, in the order of their positions.
    #[func]
    pub fn enemy_strengths(&self) -> Array<i64> {
        self.horde.enemies().iter().map(|enemy| i64::from(enemy.strength())).collect()
    }

    /// Changes the strength of enemy number `index`. False if there is no such
    /// enemy.
    #[func]
    pub fn set_enemy_strength(&mut self, index: i64, strength: i64) -> bool {
        let strength = strength.clamp(1, i64::from(MAX_STRENGTH)) as u32;
        let found = usize::try_from(index)
            .is_ok_and(|index| self.horde.set_strength(index, strength));
        self.place_figures();
        found
    }

    /// Changes the critters asked for and puts them on the map afresh.
    #[func]
    pub fn set_critters(&mut self, count: i64) {
        self.critter_count = count.clamp(0, i64::from(MAX_CRITTERS)) as u32;
        self.spawn_critters();
        self.draw(); // for the help text
    }

    /// Where the critters are, in tiles.
    #[func]
    pub fn critter_positions(&self) -> Array<Vector2> {
        self.flock
            .critters()
            .iter()
            .map(|critter| {
                let (x, y) = critter.position();
                Vector2::new(x, y)
            })
            .collect()
    }

    /// What each critter has left, in the order of their positions.
    #[func]
    pub fn critter_hit_points(&self) -> Array<i64> {
        self.flock.critters().iter().map(|critter| i64::from(critter.hit_points())).collect()
    }

    /// The temper of each critter by name, in the order of their positions.
    #[func]
    pub fn critter_tempers(&self) -> Array<GString> {
        self.flock
            .critters()
            .iter()
            .map(|critter| GString::from(&format!("{:?}", critter.temper())))
            .collect()
    }

    /// Moves critter number `index` to the middle of tile `x`, `y`. False if
    /// there is no such critter or the tile cannot be stood on.
    #[func]
    pub fn place_critter(&mut self, index: i64, x: i32, y: i32) -> bool {
        let (Some(map), Ok(index)) = (self.map.as_ref(), usize::try_from(index)) else {
            return false;
        };
        let moved = self.flock.place(map, index, TilePos::new(x, y));
        self.place_figures();
        moved
    }

    /// Changes how many hoards are buried, clamped to 0 to [MAX_HOARDS], and
    /// buries them afresh.
    #[func]
    pub fn set_hoards(&mut self, count: i64) {
        self.hoard_count = count.clamp(0, i64::from(MAX_HOARDS)) as u32;
        self.bury_hoards();
    }

    /// Marks every hoard, as if the player had read maps to all of them. False
    /// if they were all marked already.
    #[func]
    pub fn show_all_treasure(&mut self) -> bool {
        let any = self.hoards.reveal_all() > 0;
        self.sync_hoard_marks();
        any
    }

    /// Puts a treasure map in the player's pack, if they can carry it.
    #[func]
    pub fn give_treasure_map(&mut self) -> bool {
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        let taken = player.pick_up(&TREASURE_MAP, 1) > 0;
        self.place_figures();
        taken
    }

    /// Changes the piles of loose items asked for and scatters them afresh,
    /// doing away with whatever else lay about.
    #[func]
    pub fn set_loose_items(&mut self, count: i64) {
        self.item_count = count.clamp(0, i64::from(MAX_SCATTERED)) as u32;
        self.scatter_items();
        self.draw(); // for the help text
    }

    /// Where hoards lie buried, in tiles, whether the player knows it or not.
    #[func]
    pub fn treasure_positions(&self) -> Array<Vector2i> {
        self.hoards.hoards().iter().map(|hoard| Vector2i::new(hoard.pos().x, hoard.pos().y)).collect()
    }

    /// Has the player dig once at the ground of tile `x`, `y`. False if nothing
    /// came of it: out of reach, still resting, rubble or water there, or the
    /// ground dug already.
    #[func]
    pub fn dig_ground(&mut self, x: i32, y: i32) -> bool {
        matches!(self.dig_ground_at(TilePos::new(x, y), false), Dug::Ground(_))
    }

    /// Where the piles of items lie, in tiles.
    #[func]
    pub fn item_positions(&self) -> Array<Vector2> {
        self.ground.piles().iter().map(|pile| Vector2::new(pile.at.0, pile.at.1)).collect()
    }

    /// What is in each pile, as "count name", in the order of their positions.
    #[func]
    pub fn item_names(&self) -> Array<GString> {
        self.ground
            .piles()
            .iter()
            .map(|pile| GString::from(&format!("{} {}", pile.count, pile.kind.name())))
            .collect()
    }

    /// The stacks the player carries, as "count name".
    #[func]
    pub fn carried_stacks(&self) -> Array<GString> {
        self.player
            .iter()
            .flat_map(|player| player.inventory().stacks())
            .map(|stack| GString::from(&format!("{} {}", stack.count(), stack.kind().name())))
            .collect()
    }

    /// What the player's load weighs, in grams.
    #[func]
    pub fn carried_grams(&self) -> i64 {
        self.player.as_ref().map_or(0, |player| i64::from(player.load()))
    }

    /// What the player can carry, in grams.
    #[func]
    pub fn capacity_grams(&self) -> i64 {
        self.player.as_ref().map_or(0, |player| i64::from(player.capacity()))
    }

    /// Shows or hides the list of what the player carries.
    #[func]
    pub fn toggle_inventory(&mut self) {
        self.inventory_open = !self.inventory_open;
        if self.inventory_open {
            self.close_trade();
        }
        self.place_figures();
    }

    /// Has the player use an item from stack number `index`, eating it if it is
    /// food and they are hurt.
    #[func]
    pub fn use_item(&mut self, index: i64) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let Some(used) = usize::try_from(index).ok().and_then(|index| player.use_item(index))
        else {
            return;
        };
        let at = player.position();
        let plain = Color::from_rgb(0.85, 0.85, 0.85);
        match used {
            Used::Ate { kind, healed } => {
                godot_print!("You eat the {} (+{healed}).", kind.name());
                self.float(at, &format!("+{healed}"), Color::from_rgb(0.4, 1.0, 0.45), 80);
            }
            Used::Equipped { kind, replaced } => {
                godot_print!("You equip the {}.", kind.name());
                if let Some(old) = replaced {
                    godot_print!("The {} goes back in the pack.", old.name());
                }
                self.float(at, &kind.label(), Color::from_rgb(0.6, 0.85, 1.0), 64);
            }
            Used::Chart { .. } => {
                self.read_chart(index, at);
                return;
            }
            Used::NotHurt => self.float(at, "not hurt", plain, 64),
            Used::Useless => self.float(at, "no use for that", plain, 64),
        }
        self.place_figures();
    }

    /// Has the player drop one item from stack number `index` at their feet, or
    /// the whole stack. False if there was nothing to drop.
    #[func]
    pub fn drop_item(&mut self, index: i64, all: bool) -> bool {
        let (Some(player), Ok(index)) = (self.player.as_mut(), usize::try_from(index)) else {
            return false;
        };
        let count = if all { u32::MAX } else { 1 };
        let dropped = self.ground.drop_from(player, index, count);
        if dropped {
            self.sync_items();
            self.place_figures();
        }
        dropped
    }

    /// Brings a trader over to the player, whether one is already about or not.
    /// False if there is nowhere for one to stand.
    #[func]
    pub fn summon_trader(&mut self) -> bool {
        let (Some(map), Some(player)) = (self.map.as_ref(), self.player.as_ref()) else {
            return false;
        };
        let enemies: Vec<_> = self.horde.enemies().iter().map(|e| e.position()).collect();
        let came = self.visits.summon(map, player, &enemies);
        self.place_figures();
        came
    }

    /// Sends the visiting trader away. False if there was none.
    #[func]
    pub fn dismiss_trader(&mut self) -> bool {
        let gone = self.visits.dismiss();
        self.close_trade();
        self.place_figures();
        gone
    }

    #[func]
    pub fn trader_here(&self) -> bool {
        self.visits.trader().is_some()
    }

    /// Where the trader is, in tiles; the origin if there is none.
    #[func]
    pub fn trader_position(&self) -> Vector2 {
        self.visits.trader().map_or(Vector2::ZERO, |trader| {
            let (x, y) = trader.position();
            Vector2::new(x, y)
        })
    }

    /// Opens the trade window if there is a trader within reach, or closes it.
    /// Returns whether it is open now.
    #[func]
    pub fn toggle_trade(&mut self) -> bool {
        if self.trading() {
            self.close_trade();
            self.place_figures();
        } else {
            self.open_trade();
        }
        self.trading()
    }

    #[func]
    pub fn trade_open(&self) -> bool {
        self.trading()
    }

    /// The player's money.
    #[func]
    pub fn coins(&self) -> i64 {
        self.player.as_ref().map_or(0, |player| i64::from(player.coins()))
    }

    /// The trader's money; none if there is no trader.
    #[func]
    pub fn trader_coins(&self) -> i64 {
        self.visits.trader().map_or(0, |trader| i64::from(trader.coins()))
    }

    /// Each stack the trader has for sale, in order.
    #[func]
    pub fn trader_stock(&self) -> Array<GString> {
        let stacks = self.visits.trader().map_or(&[][..], |trader| trader.stock().stacks());
        listing(stacks)
    }

    /// Each stack the player has sold to the trader and can buy back, in order.
    #[func]
    pub fn trader_sold(&self) -> Array<GString> {
        let stacks = self.visits.trader().map_or(&[][..], |trader| trader.sold().stacks());
        listing(stacks)
    }

    /// Sells one item from the player's stack number `index` to the trader, or
    /// as much of the stack as can be.
    #[func]
    pub fn sell_item(&mut self, index: i64, all: bool) -> bool {
        self.order_item(Shelf::Pack, index, all)
    }

    /// Buys one item from the trader's stack number `index`, or as much of the
    /// stack as can be.
    #[func]
    pub fn buy_item(&mut self, index: i64, all: bool) -> bool {
        self.order_item(Shelf::Stock, index, all)
    }

    /// Buys back one item from stack number `index` of what the player has sold
    /// to the trader, or as much of the stack as can be.
    #[func]
    pub fn buy_back_item(&mut self, index: i64, all: bool) -> bool {
        self.order_item(Shelf::Sold, index, all)
    }

    /// What the player has left; none once they are dead.
    #[func]
    pub fn player_hit_points(&self) -> i64 {
        self.player.as_ref().map_or(0, |player| i64::from(player.hit_points()))
    }

    /// The player's level, from 1 up.
    #[func]
    pub fn player_level(&self) -> i64 {
        self.player.as_ref().map_or(1, |player| i64::from(player.level()))
    }

    /// What covers the floor at tile `x`, `y`: `"deep"`, `"shallow"`, `"wet"`,
    /// `"chasm"`, `"bridge"`, or nothing at all.
    #[func]
    pub fn cover_at(&self, x: i32, y: i32) -> GString {
        let cover = self.map.as_ref().and_then(|map| map.cover(TilePos::new(x, y)));
        match cover {
            Some(Cover::Deep) => "deep",
            Some(Cover::Shallow) => "shallow",
            Some(Cover::Wet) => "wet",
            Some(Cover::Chasm) => "chasm",
            Some(Cover::Bridge) => "bridge",
            None => "",
        }
        .into()
    }

    /// What the player has left of their stamina, rounded down.
    #[func]
    pub fn player_stamina(&self) -> i64 {
        self.player.as_ref().map_or(0, |player| player.stamina() as i64)
    }

    /// Whether the player has run out of stamina and not yet got enough back.
    #[func]
    pub fn player_exhausted(&self) -> bool {
        self.player.as_ref().is_some_and(Player::is_exhausted)
    }

    /// How well the player swims, from 0.
    #[func]
    pub fn player_swimming(&self) -> i64 {
        self.player.as_ref().map_or(0, |player| i64::from(player.swimming()))
    }

    /// Makes the player swim as well as `level`, to see what it is like.
    #[func]
    pub fn set_swimming(&mut self, level: i64) {
        if let Some(player) = self.player.as_mut() {
            player.set_swimming(level.clamp(0, i64::from(MAX_SWIMMING)) as u32);
        }
    }

    /// All the experience the player has gathered.
    #[func]
    pub fn player_experience(&self) -> i64 {
        self.player.as_ref().map_or(0, |player| i64::from(player.experience().total()))
    }

    /// What each enemy has left, in the order of their positions.
    #[func]
    pub fn enemy_hit_points(&self) -> Array<i64> {
        self.horde.enemies().iter().map(|enemy| i64::from(enemy.hit_points())).collect()
    }

    /// Starts the player over at the way in, unhurt, empty-handed and penniless,
    /// with the enemies, critters and loose items put back afresh and no trader
    /// about. The map stays as it is.
    #[func]
    pub fn respawn(&mut self) {
        // Starting over is from the top.
        if self.depth > 0 {
            self.depth = 0;
            self.player = None;
            self.rebuild();
            self.place_figures();
            return;
        }
        let Some(map) = self.map.as_ref() else {
            return;
        };
        self.levels.clear();
        let mut player = Player::spawn(map);
        player.set_strength(self.player_strength);
        self.player = Some(player);
        self.clear_floaters();
        self.spawn_enemies();
        self.spawn_critters();
        self.scatter_items();
        self.expect_visits();
        self.set_errand();
        self.place_figures();
        self.place_camera();
        self.draw(); // for the help text
    }

    /// Has the player dig once at tile `x`, `y` with what they dig with. False
    /// if nothing came of it: no rubble there, out of reach, or still resting
    /// from the last bout.
    #[func]
    pub fn dig(&mut self, x: i32, y: i32) -> bool {
        matches!(self.dig_at(TilePos::new(x, y), false), Dug::Bout(_))
    }

    /// Has the player dig at `pos`, and shows what came of it, in words too
    /// unless `quiet`.
    fn dig_at(&mut self, pos: TilePos, quiet: bool) -> Dug {
        let (Some(player), Some(map)) = (self.player.as_mut(), self.map.as_mut()) else {
            return Dug::Nothing;
        };
        let dug = player.dig(map, pos);
        match dug {
            Dug::Bout(outcome) => {
                if outcome == Dig::Cleared {
                    godot_print!("Cleared the rubble at {}, {}.", pos.x, pos.y);
                }
                self.draw();
            }
            Dug::Far if !quiet => godot_print!("That rubble is out of reach."),
            _ => {}
        }
        dug
    }

    /// The player's digging tool, or `"bare hands"`.
    #[func]
    pub fn digging_with(&self) -> GString {
        let tool = self.player.as_ref().and_then(|p| p.equipment().worn(Slot::Tool));
        tool.map_or("bare hands", ItemKind::name).into()
    }

    /// Has the player equip the best thing they carry for the equipment place
    /// numbered `slot` (see [Slot::ALL]). False if nothing carried fits.
    #[func]
    pub fn equip_best(&mut self, slot: i64) -> bool {
        let Some(slot) = usize::try_from(slot).ok().and_then(|slot| Slot::ALL.get(slot)) else {
            return false;
        };
        let Some(index) = self.player.as_ref().and_then(|p| p.best_for(*slot)) else {
            return false;
        };
        self.use_item(index as i64);
        true
    }

    /// Saves the run now. False if it was not, as when saving is off.
    #[func]
    pub fn save_now(&mut self) -> bool {
        self.save_run()
    }

    /// The file the run is saved to, or an empty text if none yet.
    #[func]
    pub fn save_file(&self) -> GString {
        GString::from(&self.save_path.as_ref().map_or(String::new(), |path| path.display().to_string()))
    }

    /// How many saved runs the window at the start offers, while it is up.
    #[func]
    pub fn runs_offered(&self) -> i64 {
        if self.load_window.is_some() { self.saved_runs.len() as i64 } else { -1 }
    }

    /// Picks from the window at the start: the run numbered `index` in the
    /// order shown, or a new run if `index` is below zero.
    #[func]
    pub fn pick_saved_run(&mut self, index: i64) {
        if self.load_window.is_some() {
            let choice = usize::try_from(index).map_or(Choice::New, Choice::Load);
            self.choose_run(choice);
        }
    }

    /// Has the player take off what is in the equipment place numbered `slot`
    /// (see [Slot::ALL]). False if there was nothing there.
    #[func]
    pub fn unequip(&mut self, slot: i64) -> bool {
        let Some(slot) = usize::try_from(slot).ok().and_then(|slot| Slot::ALL.get(slot)) else {
            return false;
        };
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        let Some(kind) = player.unequip(*slot) else {
            return false;
        };
        let at = player.position();
        godot_print!("You take off the {}.", kind.name());
        self.float(at, &format!("off: {}", kind.name()), Color::from_rgb(0.85, 0.85, 0.85), 64);
        self.place_figures();
        true
    }

    /// What the player has equipped, as `"place: item"` lines, by place.
    #[func]
    pub fn equipped(&self) -> Array<GString> {
        let Some(player) = self.player.as_ref() else {
            return Array::new();
        };
        Slot::ALL
            .iter()
            .map(|&slot| {
                let name = player.equipment().worn(slot).map_or("nothing", ItemKind::name);
                GString::from(&format!("{}: {name}", slot.name()))
            })
            .collect()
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
            chasm: ChasmParams {
                chance_percent: self.chasm_percent,
                width: self.chasm_width.clamp(1, MAX_CHASM_WIDTH),
            },
            props: PropParams { count: self.prop_count },
            collapses: CollapseParams {
                count: self.collapse_count.min(MAX_PREVIEW_COLLAPSES),
                depth: self.collapse_depth,
                effort: self.rubble_effort,
                may_cut_off: self.may_cut_off,
            },
            secrets: SecretParams { count: self.secret_rooms.min(MAX_SECRETS) },
            stairs: StairParams { up: self.depth > 0, down: true },
        }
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
            if let Some(player) = self.player.as_mut().filter(|player| player.is_alive()) {
                // No harm comes of either yet.
                if happened.rocks.iter().any(|&pos| player.overlaps(pos)) {
                    godot_print!("The rocks catch you!");
                }
                if happened.water.iter().any(|&pos| player.overlaps(pos)) {
                    godot_print!("The water catches you!");
                }
                player.get_clear(map);
            }
            self.horde.get_clear(map);
            self.flock.get_clear(map);
            self.sync_figures();
            self.sync_small_figures();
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

    /// Digs the rubble seen at a point on the screen, if the player can reach
    /// it.
    fn dig_under(&mut self, screen: Vector2, quiet: bool) {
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
            self.dig_at(pos, quiet);
            return;
        }
        // No rubble there: the ground, where the line of sight meets it, or a
        // chasm to bridge.
        let point = from + towards * (-from.y / towards.y);
        let pos = TilePos::new(point.x.round() as i32, point.z.round() as i32);
        if self.map.as_ref().is_some_and(|map| map.is_chasm(pos)) {
            self.lay_plank_at(pos, quiet);
            return;
        }
        self.dig_ground_at(pos, quiet);
    }

    /// Has the player dig the ground at `pos` for what may be buried, and shows
    /// what came of it.
    fn dig_ground_at(&mut self, pos: TilePos, quiet: bool) -> Dug {
        let (Some(player), Some(map)) = (self.player.as_mut(), self.map.as_ref()) else {
            return Dug::Nothing;
        };
        let dug = player.dig_ground(map, &mut self.hoards, pos);
        let at = (pos.x as f32, pos.y as f32);
        match dug {
            Dug::Ground(Unearthing::Barren) => {
                self.float(at, "nothing here", Color::from_rgb(0.75, 0.7, 0.65), 56);
                self.sync_hoard_marks();
            }
            Dug::Ground(Unearthing::Digging { left }) => {
                godot_print!("Something is buried here: {left} more to dig.");
            }
            Dug::Ground(Unearthing::Found) => self.unearthed(),
            Dug::Far if !quiet => godot_print!("That ground is out of reach."),
            _ => {}
        }
        dug
    }

    /// Takes in what came up out of the ground: the coins at once, and the
    /// rest spread about on the floor to be picked up.
    fn unearthed(&mut self) {
        for spoils in self.hoards.take_spoils() {
            let at = (spoils.at.x as f32, spoils.at.y as f32);
            if let Some(player) = self.player.as_mut() {
                player.earn(spoils.coins);
            }
            godot_print!("You unearth a hoard with {} coins in it.", spoils.coins);
            if !spoils.marked {
                self.learn_by_luck();
            }
            self.float(at, "Treasure!", Color::from_rgb(1.0, 0.9, 0.35), 96);
            self.float(
                (at.0, at.1 + 0.5),
                &format!("+{} coins", spoils.coins),
                Color::from_rgb(1.0, 0.85, 0.3),
                72,
            );
            for (n, &(kind, count)) in spoils.items.iter().enumerate() {
                godot_print!("  {count} {}", kind.name());
                let (sin, cos) = (n as f32 * 2.1).sin_cos();
                self.ground.put(Pile::new(kind, count, (at.0 + cos * 0.3, at.1 + sin * 0.3)));
            }
        }
        self.sync_items();
        self.sync_hoard_marks();
        self.place_figures();
    }

    /// Has the player read the treasure map in stack number `index`: it marks
    /// where the nearest hoard lies, and is used up. One that has nothing more
    /// to show is kept.
    fn read_chart(&mut self, index: i64, at: (f32, f32)) {
        let Some(pos) = self.hoards.reveal_nearest(at) else {
            self.float(at, "nothing left to find", Color::from_rgb(0.85, 0.85, 0.85), 64);
            return;
        };
        if let (Some(player), Ok(index)) = (self.player.as_mut(), usize::try_from(index)) {
            player.remove_items(index, 1);
        }
        let (distance, way) = direction_to(at, pos);
        godot_print!("The map marks a spot {distance} tiles to the {way}.");
        self.float(
            at,
            &format!("X: {distance} tiles {way}"),
            Color::from_rgb(0.95, 0.85, 0.5),
            72,
        );
        self.sync_hoard_marks();
        self.place_figures();
    }

    /// Buries the hoards afresh.
    fn bury_hoards(&mut self) {
        let Some(map) = self.map.as_ref() else {
            return;
        };
        self.hoards = Hoards::bury(map, mix(self.level_seed() ^ HOARD_STREAM), self.hoard_count);
        self.sync_hoard_marks();
    }

    /// Makes the marks on the ground afresh: an X where the player knows a
    /// hoard lies, and turned earth where they have dug.
    fn sync_hoard_marks(&mut self) {
        for mut mark in self.hoard_marks.drain(..) {
            mark.queue_free();
        }
        let marks: Vec<Gd<Node3D>> = self
            .hoards
            .marks()
            .map(x_mark)
            .chain(self.hoards.searched().map(turned_earth))
            .collect();
        for mark in &marks {
            self.base_mut().add_child(mark);
        }
        self.hoard_marks = marks;
    }

    /// Goes on digging at whatever rubble is under the pointer for as long as
    /// the left button is held, at the pace the tool allows.
    fn keep_digging(&mut self) {
        if !self.digging {
            return;
        }
        let mouse = Input::singleton().is_mouse_button_pressed(MouseButton::LEFT);
        // With a touchscreen, the first finger's mouse may be on the stick.
        let held = match self.touch.as_ref().filter(|touch| touch.is_enabled()) {
            Some(touch) => touch.digging_finger_down(mouse),
            None => mouse,
        };
        if !held || self.trading() {
            self.digging = false;
            return;
        }
        self.dig_under(self.pointer, true);
    }

    /// How tall rubble stands with `left` effort still to go.
    fn heap_height(&self, left: u32) -> f32 {
        let share = left as f32 / self.rubble_effort.max(1) as f32;
        RUBBLE_HEIGHT * share.clamp(0.25, 1.0)
    }

    /// Opens the window of test options, or shuts it.
    fn toggle_test_window(&mut self) {
        let Some(window) = self.test_window.as_mut() else {
            return;
        };
        let open = !window.is_open();
        window.set_open(open);
        if open {
            self.show_test_values();
        }
    }

    /// Puts the current value of every test option on show.
    fn show_test_values(&mut self) {
        let values: Vec<f64> = self.test_options.iter().map(|option| (option.read)(self)).collect();
        if let Some(window) = self.test_window.as_mut() {
            for (index, value) in values.into_iter().enumerate() {
                window.show_value(index, value);
            }
        }
    }

    /// Does what the window of test options has been asked to since last time,
    /// then shows how things stand. The numbers have been held to their limits
    /// by the window, and are by what they go through here as well.
    fn apply_test_requests(&mut self) {
        let Some(window) = self.test_window.as_mut().filter(|window| window.is_open()) else {
            return;
        };
        let requests = window.take_requests();
        for (index, value) in requests {
            if let Some(write) = self.test_options.get(index).map(|option| option.write) {
                write(self, value);
            }
        }
        self.show_test_values();
    }

    /// Has a collapse threaten near the player, to fall after `warning_ms`.
    fn collapse_near_player(&mut self, warning_ms: u32) {
        let Some((x, y)) = self.player.as_ref().map(Player::position) else {
            return;
        };
        self.threaten(x.round() as i32, y.round() as i32, i64::from(warning_ms));
    }

    fn add_test_window(&mut self) {
        let entries: Vec<Entry> = self.test_options.iter().map(|option| option.entry).collect();
        let window = TestWindow::new(&entries);
        self.base_mut().add_child(window.layer());
        self.test_window = Some(window);
    }

    /// Generates the map afresh and draws it. The player stays put if the spot
    /// is still open, and otherwise goes back to the way in.
    fn rebuild(&mut self) {
        // What has been changed goes for every level.
        self.levels.clear();
        self.rebuild_with(None);
    }

    /// Makes the level anew. With the player arriving from another, they keep
    /// what they had, and where they come to depends on how.
    fn rebuild_with(&mut self, arrival: Option<Arrival>) {
        let map = Map::generate(self.level_seed(), &self.params());
        self.bounds = map.bounds();
        let mut player = match (self.player.take().filter(Player::is_alive), arrival) {
            (Some(mut player), Some(arrival)) => {
                let spot = arrival.spot(&map, &player);
                player.arrive(&map, spot);
                player
            }
            (Some(player), None) if player.fits(&map) => player,
            _ => Player::spawn(&map),
        };
        player.settle(&map);
        player.set_strength(self.player_strength);
        self.player = Some(player);
        self.map = Some(map);
        self.clear_floaters();
        self.spawn_enemies();
        self.spawn_critters();
        self.scatter_items();
        self.bury_hoards();
        self.expect_visits();
        self.set_errand();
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
                .filter(|&(pos, _)| map.stair_at(pos).is_none())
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
        // The bottom of a chasm, far down; planks laid on it, short of a
        // bridge, a little below the floor; and bridges level with it.
        let (planked, open): (Vec<TilePos>, Vec<TilePos>) =
            covered(Cover::Chasm).into_iter().partition(|&pos| map.planks_at(pos) > 0);
        holder.add_child(&batch(&open, FLOOR_DEPTH, -CHASM_DROP, Color::from_rgb(0.05, 0.04, 0.04)));
        holder.add_child(&batch(&planked, 0.1, -0.35, Color::from_rgb(0.42, 0.29, 0.16)));
        holder.add_child(&chasm_rims(&map));
        if let Some(spot) = map.stairs_up() {
            holder.add_child(&stairs_up_figure(spot));
        }
        if let Some(spot) = map.stairs_down() {
            holder.add_child(&stairs_down_figure(spot));
        }
        let bridges = covered(Cover::Bridge);
        holder.add_child(&batch(&bridges, FLOOR_DEPTH, -FLOOR_DEPTH / 2.0, Color::from_rgb(0.62, 0.44, 0.24)));
        for (tiles, color) in [
            (covered(Cover::Shallow), Color::from_rgb(0.18, 0.55, 0.58)),
            (covered(Cover::Deep), Color::from_rgb(0.05, 0.24, 0.40)),
        ] {
            let y = -WATER_DROP - WATER_DEPTH / 2.0;
            holder.add_child(&batch(&tiles, WATER_DEPTH, y, color));
        }
        let walls: Vec<TilePos> = map.walls().into_iter().collect();
        // Footings reach down as far as the floor, so no gap shows beside
        // water, and mark where a wall stands once it is cut away.
        let mut footing = StandardMaterial3D::new_gd();
        footing.set_albedo(Color::from_rgb(0.24, 0.22, 0.21));
        // The wall above would otherwise leave them pitch dark.
        footing.set_flag(Flags::DONT_RECEIVE_SHADOWS, true);
        let size = Vector3::new(1.0, FLOOR_DEPTH, 1.0);
        holder.add_child(&instances(&walls, size, -FLOOR_DEPTH / 2.0, &footing));
        // Looking north, a wall hides nothing worth seeing unless there is
        // floor or water right behind it. Others stay solid.
        let (hiding, solid): (Vec<TilePos>, Vec<TilePos>) = walls.into_iter().partition(|pos| {
            let behind = pos.offset(0, -1);
            map.tile(behind).is_some() || map.cover(behind).is_some_and(Cover::is_water)
        });
        let size = Vector3::new(1.0, WALL_HEIGHT, 1.0);
        for (tiles, material) in [
            (hiding, self.wall_material.as_ref()),
            (solid, self.solid_wall_material.as_ref()),
        ] {
            if let Some(material) = material {
                holder.add_child(&instances(&tiles, size, WALL_HEIGHT / 2.0, material));
            }
        }
        for prop in map.props() {
            self.draw_prop(prop, &mut holder);
        }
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

        let stats = self.player.as_ref().map_or(PLAYER_STATS, Player::stats);
        if let Some(label) = self.label.as_mut() {
            label.set_text(&format!(
                "Seed {}   locations {}   corridors {}\n\
                 WASD: walk   P: follow the player   Tab / Esc: hide help\n\
                 Arrows: pan   wheel: zoom   F: fit the whole map\n\
                 F1: test options (seed, river, enemies, strength, and more)\n\
                 Right mouse (hold): strike the nearest enemy or critter in range\n\
                 Walk onto things to pick them up\n\
                 I: inventory (Enter equips)\n\
                 O (or click them): trade with a trader\n\
                 attack {}, {} blows a second, range {}\n\
                 Left click (hold): dig rubble within reach ({} tiles left), or the ground at an X\n\
                 I, then Enter on a treasure map: read it\n\
                 E: search the walls around for secret rooms (costs stamina)\n\
                 Left click (hold) a chasm, with planks: bridge it; walk into it: fall to the next depth\n\
                 Walk onto stairs to go down or up a level\n\
                 Stand still by deep water with a fishing rod: fish",
                self.seed,
                map.locations().len(),
                map.links().len(),
                stats.attack,
                stats.attack_speed,
                stats.melee_range,
                map.rubble_tiles().count(),
            ));
        }
        self.map = Some(map);
    }

    /// Goes back to keeping the player in the middle of a close view.
    fn follow_player(&mut self) {
        self.following = true;
        self.zoom = PLAY_ZOOM;
        self.place_camera();
    }

    /// Centres on the map and zooms until all of it is visible.
    fn fit_view(&mut self) {
        self.following = false;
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
        self.place_figures(); // the strengths go with the help
    }

    /// Closes one open window, if there is one: trading or the inventory before
    /// the help, which lies beneath them. Never opens anything. Dialogs that call for an
    /// answer are not windows in this sense.
    fn close_window(&mut self) {
        if self.test_window.as_ref().is_some_and(TestWindow::is_open) {
            self.toggle_test_window();
        } else if self.trading() {
            self.close_trade();
            self.place_figures();
        } else if self.inventory_open {
            self.toggle_inventory();
        } else if self.label.as_ref().is_some_and(|label| label.is_visible()) {
            self.toggle_help();
        }
    }

    fn scale_zoom(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(8.0, 600.0);
        self.place_camera();
    }

    /// Puts the enemies on the map afresh, with figures to match.
    fn spawn_enemies(&mut self) {
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let seed = mix(self.level_seed() ^ ENEMY_STREAM);
        self.horde = Horde::spawn(map, seed, self.enemy_count);
        self.sync_figures();
        self.place_figures();
    }

    /// Puts the critters on the map afresh, with figures to match.
    fn spawn_critters(&mut self) {
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let seed = mix(self.level_seed() ^ CRITTER_STREAM);
        self.flock = Flock::spawn(map, seed, self.critter_count);
        self.sync_small_figures();
        self.place_figures();
    }

    /// Scatters loose items about the map afresh, with figures to match.
    fn scatter_items(&mut self) {
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let seed = mix(self.level_seed() ^ LOOT_STREAM);
        self.ground = Ground::scatter(map, seed, self.item_count);
        self.sync_items();
        self.place_figures();
    }

    /// Makes the figures of the items afresh, as they differ from kind to kind.
    fn sync_items(&mut self) {
        for (mut figure, _) in self.item_figures.drain(..) {
            figure.queue_free();
        }
        let figures: Vec<_> =
            self.ground.piles().iter().map(|pile| item_figure(pile.kind)).collect();
        for (figure, _) in &figures {
            self.base_mut().add_child(figure);
        }
        self.item_figures = figures;
    }

    /// Has traders start their visits afresh.
    /// Shows the window of saved runs, if saving is on and there are any.
    fn offer_runs(&mut self) {
        if !self.saving {
            return;
        }
        let paths = save::list(&self.saves_dir());
        if paths.is_empty() {
            return;
        }
        let now = save::now();
        let offers: Vec<Offer> = paths
            .iter()
            .map(|path| {
                let title = path.file_stem().map_or(String::new(), |stem| {
                    stem.to_string_lossy().replace('-', " ").replacen('r', "R", 1)
                });
                match save::read(path) {
                    Ok(save) => Offer { title, summary: save.summary(now), readable: true },
                    Err(why) => {
                        Offer { title, summary: format!("cannot be read: {why}"), readable: false }
                    }
                }
            })
            .collect();
        let mut window = LoadWindow::new(&offers);
        self.base_mut().add_child(window.layer());
        window.open();
        self.saved_runs = paths;
        self.load_window = Some(window);
    }

    /// Acts on whatever was picked in the window of saved runs.
    fn pick_run(&mut self) {
        let Some(window) = self.load_window.as_mut() else {
            return;
        };
        if let Some(choice) = window.take_choices().into_iter().next() {
            self.choose_run(choice);
        }
    }

    /// Takes up a saved run, or goes on with the new one already made, and
    /// does away with the window that offered them.
    fn choose_run(&mut self, choice: Choice) {
        if let Some(window) = self.load_window.take() {
            window.layer().clone().queue_free();
        }
        let runs = std::mem::take(&mut self.saved_runs);
        self.save_path = None;
        self.since_save = 0.0;
        let Choice::Load(index) = choice else {
            return;
        };
        let Some(path) = runs.get(index) else {
            return;
        };
        match save::read(path) {
            Ok(save) => self.take_up(save, path.clone()),
            Err(why) => godot_warn!("Could not take up {}: {why}", path.display()),
        }
    }

    /// Puts the world as it was saved in place of what is there.
    fn take_up(&mut self, save: SaveGame, path: PathBuf) {
        let SaveGame { seed, depth, map, player, horde, flock, ground, hoards, visits, others, quest, .. } =
            save;
        self.close_trade();
        self.inventory_open = false;
        self.seed = seed;
        self.depth = depth;
        self.levels = others;
        self.player_strength = player.strength();
        self.bounds = map.bounds();
        self.map = Some(map);
        self.player = Some(player);
        self.horde = horde;
        self.flock = flock;
        self.ground = ground;
        self.hoards = hoards;
        self.visits = visits;
        self.quest = quest;
        // Saves from before there were stairs are given them.
        let stairs = self.params().stairs;
        if let Some(map) = self.map.as_mut() {
            map.add_stairs(&stairs);
            if let Some(player) = self.player.as_mut() {
                player.settle(map);
            }
        }
        // And those from before there were errands, one of them.
        if self.quest.is_none() {
            self.set_errand();
        }
        self.sync_quest();
        self.clear_floaters();
        self.draw();
        self.sync_figures();
        self.sync_small_figures();
        self.sync_items();
        self.sync_hoard_marks();
        self.show_warning();
        self.following = true;
        self.place_figures();
        self.place_camera();
        self.save_path = Some(path);
        self.since_save = 0.0;
    }

    /// Saves now and then while playing, and lets the run go once the player
    /// is dead.
    fn keep_saving(&mut self, seconds: f64) {
        if !self.saving {
            return;
        }
        if self.player.as_ref().is_some_and(|player| !player.is_alive()) {
            self.forget_run();
            return;
        }
        self.since_save += seconds;
        if self.since_save >= AUTOSAVE_SECONDS {
            self.save_run();
        }
    }

    /// Writes the run over its save, or to a new file if it has none yet.
    /// A run whose player is dead is not saved, and its save goes.
    fn save_run(&mut self) -> bool {
        self.since_save = 0.0;
        if !self.saving || self.load_window.is_some() {
            return false;
        }
        let (Some(map), Some(player)) = (self.map.as_ref(), self.player.as_ref()) else {
            return false;
        };
        if !player.is_alive() {
            self.forget_run();
            return false;
        }
        let mut save = SaveGame::new(
            self.seed,
            map.clone(),
            player.clone(),
            self.horde.clone(),
            self.flock.clone(),
            self.ground.clone(),
            self.hoards.clone(),
            self.visits.clone(),
        );
        save.depth = self.depth;
        save.others.clone_from(&self.levels);
        save.quest.clone_from(&self.quest);
        let dir = self.saves_dir();
        let path = self.save_path.get_or_insert_with(|| save::fresh_path(&dir));
        match save::write(path, &save) {
            Ok(()) => true,
            Err(why) => {
                godot_warn!("Could not save to {}: {why}", path.display());
                false
            }
        }
    }

    /// The folder for saves, as a path the file system knows.
    fn saves_dir(&self) -> PathBuf {
        let folder = ProjectSettings::singleton().globalize_path(&self.save_folder);
        PathBuf::from(folder.to_string())
    }

    /// Does away with the run's save: it is over.
    fn forget_run(&mut self) {
        let Some(path) = self.save_path.take() else {
            return;
        };
        match std::fs::remove_file(&path) {
            Ok(()) => godot_print!("The run is over, and its save is gone."),
            Err(why) => godot_warn!("Could not remove {}: {why}", path.display()),
        }
    }

    /// The seed for the level the player is on.
    fn level_seed(&self) -> u64 {
        if self.depth == 0 {
            self.seed as u64
        } else {
            mix(self.seed as u64 ^ mix(DEPTH_STREAM ^ u64::from(self.depth)))
        }
    }

    /// The player goes over the edge of a chasm: hurt, and if they live, on
    /// the level below.
    fn fall_into_chasm(&mut self) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let at = player.position();
        let damage = player.fall();
        let red = Color::from_rgb(1.0, 0.35, 0.3);
        if !player.is_alive() {
            godot_print!("You fall into the chasm, and do not get up again.");
            self.float(at, &format!("-{damage}"), red, 80);
            self.place_figures();
            return;
        }
        godot_print!("You fall into the chasm, down to depth {} (-{damage}).", self.depth + 2);
        self.change_level(self.depth + 1, Arrival::Fall);
        if let Some(player) = self.player.as_ref() {
            let at = player.position();
            self.float(at, &format!("-{damage}"), red, 80);
            self.float((at.0, at.1 - 0.6), &format!("depth {}", self.depth + 1), red, 64);
        }
        // No going back to before the fall.
        self.save_run();
    }

    /// Goes up or down the stairs the player has stepped onto.
    fn climb(&mut self, way: Way) {
        let depth = match way {
            Way::Down => self.depth + 1,
            Way::Up => self.depth.saturating_sub(1),
        };
        if depth == self.depth {
            return;
        }
        if way == Way::Down && self.quest.as_ref().is_some_and(Quest::bars_stairs) {
            if let Some(player) = self.player.as_ref() {
                let at = player.position();
                self.float(at, "the way is barred", Color::from_rgb(1.0, 0.8, 0.4), 56);
            }
            return;
        }
        godot_print!("You take the stairs to depth {}.", depth + 1);
        self.change_level(depth, Arrival::Stairs(way));
        if let Some(player) = self.player.as_ref() {
            let color = Color::from_rgb(0.9, 0.9, 0.95);
            self.float(player.position(), &format!("depth {}", depth + 1), color, 64);
        }
        self.save_run();
    }

    /// Takes the player to the level at `depth`, leaving this one as it is. A
    /// level not been on before is made.
    fn change_level(&mut self, depth: u32, arrival: Arrival) {
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let left = Level {
            map: map.clone(),
            horde: self.horde.clone(),
            flock: self.flock.clone(),
            ground: self.ground.clone(),
            hoards: self.hoards.clone(),
            visits: self.visits.clone(),
            quest: self.quest.clone(),
        };
        self.close_trade();
        self.digging = false;
        self.teetering = false;
        self.levels.insert(self.depth, left);
        self.depth = depth;
        match self.levels.remove(&depth) {
            Some(level) => self.return_to(level, arrival),
            None => self.rebuild_with(Some(arrival)),
        }
        self.following = true;
        self.place_figures();
        self.place_camera();
    }

    /// Puts a level back as it was left, with the player come to it.
    fn return_to(&mut self, level: Level, arrival: Arrival) {
        let Level { map, horde, flock, ground, hoards, visits, quest } = level;
        self.quest = quest;
        self.bounds = map.bounds();
        if let Some(player) = self.player.as_mut() {
            let spot = arrival.spot(&map, player);
            player.arrive(&map, spot);
        }
        self.map = Some(map);
        self.horde = horde;
        self.flock = flock;
        self.ground = ground;
        self.hoards = hoards;
        self.visits = visits;
        self.clear_floaters();
        self.draw();
        self.sync_figures();
        self.sync_small_figures();
        self.sync_items();
        self.sync_hoard_marks();
        self.sync_quest();
        self.show_warning();
    }

    /// Shows the player teetering at a chasm's edge, with a quiet word when it
    /// begins, or has them fall once they go over.
    fn teeter(&mut self, edge: Edge) {
        match edge {
            Edge::Safe => self.teetering = false,
            Edge::Teetering { .. } => {
                if !self.teetering
                    && let Some(player) = self.player.as_ref()
                {
                    let at = player.position();
                    self.float(at, "careful!", Color::from_rgb(1.0, 0.8, 0.4), 44);
                }
                self.teetering = true;
            }
            Edge::Over => {
                self.teetering = false;
                self.fall_into_chasm();
            }
        }
    }

    /// Lets the player fish, if they stand still by deep water with a rod,
    /// and shows what bites.
    fn go_fishing(&mut self, still: bool, seconds: f32) {
        let (Some(player), Some(map)) = (self.player.as_mut(), self.map.as_ref()) else {
            return;
        };
        let at = player.position();
        self.fishing = None;
        match player.fish(map, still, seconds) {
            Fished::Caught { kind, kept: true } => {
                godot_print!("You catch a {}.", kind.name());
                self.float(at, &format!("+1 {}", kind.name()), Color::from_rgb(0.6, 0.9, 1.0), 64);
            }
            Fished::Caught { kind, kept: false } => {
                godot_print!("You catch a {}, but have no room for it.", kind.name());
                self.float(at, "no room: let go", Color::from_rgb(0.85, 0.85, 0.85), 56);
            }
            Fished::Waiting(percent) => self.fishing = Some(percent),
            Fished::Not => {}
        }
    }

    /// Everything to do with secret rooms as time passes: leaning on a hidden
    /// door, noticing one in passing, the search under way, and the clue a
    /// fight gives.
    fn go_seeking(&mut self, heading: (f32, f32), still: bool, fighting: bool, seconds: f32) {
        let (Some(player), Some(map)) = (self.player.as_mut(), self.map.as_ref()) else {
            return;
        };
        let at = player.position();
        self.clue_wait = (self.clue_wait - seconds).max(0.0);
        let leaned = player.lean(map, heading.0, heading.1, seconds);
        let noticed = player.notice_secret(map);
        let searched = player.search_on(map, still, seconds);
        let clue = fighting
            && self.clue_wait <= 0.0
            && player.secrets_within(map, CLUE_REACH).next().is_some();
        if clue {
            self.clue_wait = CLUE_SECONDS;
            godot_print!("There's a secret nearby.");
            self.float(at, "There's a secret nearby", Color::from_rgb(0.85, 0.7, 1.0), 64);
        }
        self.searching = None;
        if let Some(index) = leaned {
            // Stumbled upon, which teaches them something.
            self.open_secret(index, true);
        }
        if let Some(index) = noticed {
            self.open_secret(index, false);
        }
        match searched {
            Searching::Busy(percent) => self.searching = Some(percent),
            Searching::Done(found) => {
                if found.is_empty() {
                    self.float(at, "found nothing", Color::from_rgb(0.75, 0.7, 0.65), 56);
                }
                for index in found {
                    self.open_secret(index, false);
                }
            }
            Searching::Not => {}
        }
    }

    /// Opens secret room number `index`, with what lies in it, and draws the
    /// map anew. One found by `accident` makes the player better at searching.
    fn open_secret(&mut self, index: usize, accident: bool) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        if !map.open_secret(index) {
            return;
        }
        let secret = &map.secrets()[index];
        let (door, room, loot_seed) =
            (secret.door()[0], secret.room().to_vec(), secret.loot_seed());
        self.bounds = map.bounds();
        godot_print!("You find a secret room!");
        let door = (door.x as f32, door.y as f32);
        self.float(door, "A secret room!", Color::from_rgb(0.85, 0.7, 1.0), 96);
        let mut rng = Rng::new(mix(self.level_seed() ^ SECRET_LOOT_STREAM ^ loot_seed));
        for (kind, count) in trove(&mut rng) {
            let pos = room[rng.range(0, room.len() as i32 - 1) as usize];
            self.ground.put(Pile::new(kind, count, (pos.x as f32, pos.y as f32)));
        }
        if accident {
            self.learn_by_luck();
        }
        self.sync_items();
        self.draw();
    }

    /// The player gets better at searching for a lucky find, and is told so.
    fn learn_by_luck(&mut self) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let at = player.position();
        if player.learn_search() > 0.0 {
            let text = format!("Search {}%", player.search().percent() as u32);
            self.float((at.0, at.1 - 0.8), &text, Color::from_rgb(0.85, 0.7, 1.0), 72);
        }
    }

    /// Has the player lay a plank on the chasm at `pos`, and shows what came of
    /// it.
    fn lay_plank_at(&mut self, pos: TilePos, quiet: bool) -> Laid {
        let (Some(player), Some(map)) = (self.player.as_mut(), self.map.as_mut()) else {
            return Laid::Nothing;
        };
        let laid = player.lay_plank(map, pos);
        let at = (pos.x as f32, pos.y as f32);
        let wood = Color::from_rgb(0.85, 0.65, 0.4);
        match laid {
            Laid::Plank { left } => {
                self.float(at, &format!("plank: {left} more"), wood, 52);
                self.draw();
            }
            Laid::Bridged => {
                godot_print!("A bridge spans the chasm at {}, {}.", pos.x, pos.y);
                self.float(at, "bridged", wood, 60);
                self.draw();
            }
            Laid::NoPlanks if !quiet => self.float(at, "no planks", Color::from_rgb(0.85, 0.85, 0.85), 56),
            Laid::Far if !quiet => godot_print!("That chasm is out of reach."),
            _ => {}
        }
        laid
    }

    fn expect_visits(&mut self) {
        self.close_trade();
        self.visits = Visits::new(mix(self.level_seed() ^ TRADER_STREAM));
    }

    /// Gives the level its errand, with what shows of it.
    fn set_errand(&mut self) {
        let seed = mix(self.level_seed() ^ QUEST_STREAM);
        self.quest = self.map.as_ref().and_then(|map| Quest::make(map, seed));
        self.sync_quest();
    }

    /// Lets the player get on with the errand, and tells of it.
    fn run_errand(&mut self) {
        let (Some(quest), Some(player)) = (self.quest.as_mut(), self.player.as_mut()) else {
            return;
        };
        let level = player.level();
        let news = quest.update(player);
        if news.is_empty() {
            return;
        }
        let (x, y) = player.position();
        let climbed = Some(player.level()).filter(|&now| now > level);
        let color = Color::from_rgb(1.0, 0.9, 0.45);
        for (line, item) in (0..).zip(&news) {
            let text = match *item {
                Errands::Gathered { goods, .. } => format!("+1 {}", goods.name()),
                Errands::HandedOver { left } => format!("thanks, {left} to go"),
                Errands::Paid { coins, experience } => {
                    format!("Quest done! +{} +{experience} xp", money(coins))
                }
                Errands::Unbarred { latch, experience } => {
                    format!("The {} opens the way down! +{experience} xp", latch.name())
                }
            };
            godot_print!("{text}");
            self.float((x, y - line as f32 * 0.6), &text, color, 64);
        }
        self.show_experience(&[], climbed);
        self.sync_quest();
    }

    /// Makes the figures of the errand afresh.
    fn sync_quest(&mut self) {
        if let Some(mut old) = self.quest_figures.take() {
            old.queue_free();
        }
        let Some(quest) = self.quest.as_ref() else {
            return;
        };
        let mut holder = Node3D::new_alloc();
        match quest.errand() {
            Errand::Gather { goods, to, at, lying, .. } => {
                for &pos in lying {
                    holder.add_child(&goods_figure(*goods, pos));
                }
                holder.add_child(&receiver_figure(*to, *at));
            }
            Errand::Unbar { latch, at, done } => {
                holder.add_child(&latch_figure(*latch, *at, *done));
                if !*done && let Some(stair) = self.map.as_ref().and_then(Map::stairs_down) {
                    holder.add_child(&bars_figure(stair));
                }
            }
        }
        self.base_mut().add_child(&holder);
        self.quest_figures = Some(holder);
    }

    /// Lets the trader come and go, and tells of it.
    fn pass_visits(&mut self, seconds: f32) {
        let trading = self.trading();
        let (Some(map), Some(player)) = (self.map.as_ref(), self.player.as_ref()) else {
            return;
        };
        let enemies: Vec<_> = self.horde.enemies().iter().map(|e| e.position()).collect();
        let news = self.visits.update(map, player, &enemies, trading, seconds);
        let Some(news) = news else {
            return;
        };
        let color = Color::from_rgb(0.8, 0.65, 1.0);
        let at = self.visits.trader().map(|trader| trader.position());
        match news {
            News::Arrived => godot_print!("A trader has arrived."),
            News::LeavingSoon => godot_print!("The trader is about to move on."),
            News::Left => godot_print!("The trader moves on."),
        }
        if let Some(at) = at {
            let words = if news == News::Arrived { "wares!" } else { "off soon" };
            self.float(at, words, color, 72);
        }
    }

    /// Shuts the trade window once there is no trading to be done, and carries
    /// out what a held mouse asks for.
    fn pass_trading(&mut self, seconds: f32) {
        if !self.trading() {
            return;
        }
        if !self.may_trade() {
            self.close_trade();
            return;
        }
        let held = Input::singleton().is_mouse_button_pressed(MouseButton::LEFT);
        let order = self.trade_window.as_mut().and_then(|window| {
            if !held {
                window.release();
            }
            window.tick(seconds)
        });
        if let Some(order) = order {
            self.carry_out(order);
        }
    }

    /// Whether the trade window is open.
    fn trading(&self) -> bool {
        self.trade_window.as_ref().is_some_and(TradeWindow::is_open)
    }

    /// Whether there is a trader at hand for a living player.
    fn may_trade(&self) -> bool {
        let (Some(map), Some(player), Some(trader)) =
            (self.map.as_ref(), self.player.as_ref(), self.visits.trader())
        else {
            return false;
        };
        player.is_alive() && trader.in_reach(map, player)
    }

    /// Opens the trade window, or says why not.
    fn open_trade(&mut self) {
        let Some((at, empty_handed)) = self
            .player
            .as_ref()
            .filter(|player| player.is_alive())
            .map(|player| (player.position(), player.inventory().is_empty()))
        else {
            return;
        };
        if !self.may_trade() {
            let why = if self.visits.trader().is_some() {
                "too far to trade"
            } else {
                "no trader here"
            };
            self.float(at, why, Color::from_rgb(0.85, 0.85, 0.85), 64);
            return;
        }
        self.inventory_open = false;
        if let Some(window) = self.trade_window.as_mut() {
            // On the side there is most likely something to do with.
            window.open(if empty_handed { Party::Trader } else { Party::Player });
        }
        self.place_figures();
    }

    fn close_trade(&mut self) {
        if let Some(window) = self.trade_window.as_mut() {
            window.close();
        }
    }

    /// Acts on a key meant for the trade window. False if it was not, as when
    /// the window is closed.
    fn trade_key(&mut self, key: Key, shift: bool) -> bool {
        let Some(window) = self.trade_window.as_mut().filter(|window| window.is_open()) else {
            return false;
        };
        match window.key(key, shift) {
            Pressed::Ignored => return false,
            Pressed::Taken => self.place_figures(),
            Pressed::Order(order) => {
                self.carry_out(order);
            }
        }
        true
    }

    /// Has items change hands. True if any did.
    fn carry_out(&mut self, order: Order) -> bool {
        let (Some(map), Some(player), Some(trader)) =
            (self.map.as_ref(), self.player.as_mut(), self.visits.trader_mut())
        else {
            return false;
        };
        let Order { from, index, count } = order;
        let (verb, outcome) = match from {
            Shelf::Pack => ("sell", trader.player_sells(map, player, index, count)),
            Shelf::Stock => ("buy", trader.player_buys(map, player, index, count)),
            Shelf::Sold => ("buy back", trader.player_buys_back(map, player, index, count)),
        };
        if let Ok(deal) = outcome {
            let name = deal.kind.name();
            godot_print!("You {verb} {} {name} for {}.", deal.count, money(deal.coins));
        }
        if let Some(window) = self.trade_window.as_mut() {
            window.report(from, outcome);
        }
        self.place_figures();
        outcome.is_ok()
    }

    fn order_item(&mut self, from: Shelf, index: i64, all: bool) -> bool {
        let Ok(index) = usize::try_from(index) else {
            return false;
        };
        let count = if all { u32::MAX } else { 1 };
        self.carry_out(Order { from, index, count })
    }

    /// Whether a point on the screen is on the trader's figure.
    fn trader_under(&self, screen: Vector2) -> bool {
        let (Some(camera), Some(trader)) = (self.camera.as_ref(), self.visits.trader()) else {
            return false;
        };
        let from = camera.project_ray_origin(screen);
        let towards = camera.project_ray_normal(screen);
        // Where the line of sight passes the middle of the figure.
        let point = from + towards * ((PLAYER_HEIGHT / 2.0 - from.y) / towards.y);
        let (x, y) = trader.position();
        (point.x - x).hypot(point.z - y) <= CLICK_ON
    }

    /// Whether the keys for picking from the inventory are in force.
    fn choosing(&self) -> bool {
        self.inventory_open && self.player.as_ref().is_some_and(Player::is_alive)
    }

    /// Acts on a key meant for the inventory. False if it was not.
    fn inventory_key(&mut self, key: Key, shift: bool) -> bool {
        let stacks = self.player.as_ref().map_or(0, |p| p.inventory().stacks().len());
        // What is picked is a place for equipment, or else a stack.
        let place = Slot::ALL.get(self.selected).copied();
        let stack = self.selected.checked_sub(Slot::ALL.len());
        match key {
            Key::UP => self.selected = self.selected.saturating_sub(1),
            Key::DOWN => {
                self.selected = (self.selected + 1).min((Slot::ALL.len() + stacks).saturating_sub(1));
            }
            Key::ENTER => match (place, stack) {
                (Some(place), _) => {
                    if !self.unequip(place.index() as i64) {
                        self.equip_best(place.index() as i64);
                    }
                }
                (None, Some(stack)) => self.use_item(stack as i64),
                _ => {}
            },
            Key::DELETE => {
                if let Some(stack) = stack {
                    self.drop_item(stack as i64, shift);
                }
            }
            _ => return false,
        }
        self.place_figures();
        true
    }

    /// Writes out what the player carries, if the list is open.
    fn list_inventory(&mut self) {
        let (Some(panel), Some(player)) = (self.inventory_panel.as_mut(), self.player.as_ref())
        else {
            return;
        };
        panel.set_visible(self.inventory_open);
        let stacks = player.inventory().stacks();
        let rows = Slot::ALL.len() + stacks.len();
        self.selected = self.selected.min(rows - 1);
        let mut lines = vec![
            "Inventory   (I / Esc: close)".to_string(),
            format!("Carrying {}   {}", load(player), money(player.coins())),
            String::new(),
        ];
        for slot in Slot::ALL {
            let mark = if slot.index() == self.selected { ">" } else { "   " };
            let held = match player.equipment().worn(slot) {
                Some(kind) => {
                    let fitting = kind.fitting().map(|fitting| fitting.describe());
                    format!("{}   ({})", kind.name(), fitting.unwrap_or_default())
                }
                None => match slot {
                    Slot::Tool => "bare hands".to_string(),
                    _ => "-".to_string(),
                },
            };
            lines.push(format!("{mark} {} {:<7} {held}", slot.category().icon(), slot.name()));
        }
        lines.push(format!("    Armor stops {}% of damage", player.equipment().gear().protection));
        lines.push(String::new());
        if stacks.is_empty() {
            lines.push("Nothing carried.".to_string());
        }
        // As many as fit, with the picked one among them.
        let picked = self.selected.saturating_sub(Slot::ALL.len());
        let first = picked
            .saturating_sub(LISTED_STACKS / 2)
            .min(stacks.len().saturating_sub(LISTED_STACKS));
        if first > 0 {
            lines.push(format!("    ... {first} more above"));
        }
        for (index, stack) in stacks.iter().enumerate().skip(first).take(LISTED_STACKS) {
            let kind = stack.kind();
            let mark = if index + Slot::ALL.len() == self.selected { ">" } else { "   " };
            let count = if kind.stacks() {
                format!("   {} of {}", stack.count(), kind.stack_limit())
            } else {
                String::new()
            };
            // Something to wear or wield that beats what is on.
            let better = if player.is_upgrade(kind) { UPGRADE_MARK } else { "\u{2003}" };
            let note = match kind.fitting() {
                _ if kind.heals() > 0 => "   (food)".to_string(),
                Some(fitting) => format!("   ({})", fitting.describe()),
                None => String::new(),
            };
            lines.push(format!(
                "{mark}{better} {}{count}   {}{note}",
                kind.label(),
                kilograms(stack.grams())
            ));
        }
        let below = stacks.len().saturating_sub(first + LISTED_STACKS);
        if below > 0 {
            lines.push(format!("    ... {below} more below"));
        }
        lines.push(String::new());
        lines.push("Up / Down: choose   Enter: eat, equip, or take off (on an empty place: wear the best)".to_string());
        lines.push(format!("Delete: drop one   Shift + Delete: drop the stack   {UPGRADE_MARK}: better than what you have on"));
        panel.set_text(&lines.join("\n"));
    }

    /// Tells what was picked up, and what was too heavy to.
    fn show_pickups(&mut self, pickups: &[Pickup]) {
        for pickup in pickups {
            let name = pickup.kind.name();
            if pickup.taken > 0 {
                let text = format!("+{} {}", pickup.taken, pickup.kind.label());
                self.float(pickup.at, &text, Color::from_rgb(0.95, 0.95, 1.0), 56);
                godot_print!("You pick up {} {name}.", pickup.taken);
            }
            if pickup.left > 0 {
                self.float(pickup.at, "too heavy", Color::from_rgb(1.0, 0.6, 0.2), 56);
                godot_print!("{} {name} is more than you can carry.", pickup.left);
            }
        }
    }

    /// Makes as many figures as there are critters.
    fn sync_small_figures(&mut self) {
        while self.critter_figures.len() > self.flock.critters().len() {
            if let Some(mut figure) = self.critter_figures.pop() {
                figure.root.queue_free();
            }
        }
        while self.critter_figures.len() < self.flock.critters().len() {
            let figure = CritterFigure::new();
            self.base_mut().add_child(&figure.root);
            self.critter_figures.push(figure);
        }
    }

    /// Makes as many enemy figures as there are enemies.
    fn sync_figures(&mut self) {
        while self.enemy_figures.len() > self.horde.enemies().len() {
            if let Some(mut figure) = self.enemy_figures.pop() {
                figure.root.queue_free();
            }
        }
        while self.enemy_figures.len() < self.horde.enemies().len() {
            // A cone, to tell them from the player at a glance.
            let mut mesh = CylinderMesh::new_gd();
            mesh.set_top_radius(0.0);
            mesh.set_bottom_radius(ENEMY_RADIUS);
            mesh.set_height(ENEMY_HEIGHT);
            let mut cone = MeshInstance3D::new_alloc();
            cone.set_mesh(&mesh);
            let mut tag = Label3D::new_alloc();
            tag.set_billboard_mode(BillboardMode::ENABLED);
            tag.set_draw_flag(DrawFlags::DISABLE_DEPTH_TEST, true);
            tag.set_font_size(64);
            tag.set_outline_size(16);
            tag.set_pixel_size(0.008);
            // The camera never rotates, so the bar can simply be tilted to
            // face it.
            let mut bar = Node3D::new_alloc();
            bar.set_rotation_degrees(Vector3::new(-CAMERA_PITCH, 0.0, 0.0));
            let rim = 0.05;
            let back = Color::from_rgb(0.05, 0.02, 0.02);
            bar.add_child(&strip(BAR_WIDTH + rim, BAR_HEIGHT + rim, back, 1));
            let fill = strip(BAR_WIDTH, BAR_HEIGHT, Color::from_rgb(0.3, 0.95, 0.3), 2);
            bar.add_child(&fill);
            let mut root = Node3D::new_alloc();
            root.add_child(&cone);
            root.add_child(&tag);
            root.add_child(&bar);
            self.base_mut().add_child(&root);
            self.enemy_figures.push(Figure { root, cone, tag, bar, fill });
        }
    }

    /// Puts the player's and the enemies' figures where they are, and keeps the
    /// player and the enemies near them in sight.
    fn place_figures(&mut self) {
        let (Some(player), Some(map)) = (self.player.as_ref(), self.map.as_ref()) else {
            return;
        };
        // How low a figure sits when wading or swimming.
        let sink = |pos: TilePos| match map.cover(pos) {
            Some(Cover::Deep) => SWIM_SINK,
            Some(Cover::Shallow) => WATER_DROP,
            Some(Cover::Wet | Cover::Chasm | Cover::Bridge) | None => 0.0,
        };
        let (x, y) = player.position();
        if let Some(avatar) = self.avatar.as_mut() {
            let height = PLAYER_HEIGHT / 2.0 - sink(player.tile());
            avatar.set_position(Vector3::new(x, height, y));
            // A wobble while teetering at an edge.
            let wobble = if self.teetering { (self.clock * TEETER_WOBBLE_SPEED).sin() as f32 } else { 0.0 };
            avatar.set_rotation(Vector3::new(wobble * TEETER_LEAN, 0.0, wobble * TEETER_LEAN));
            avatar.set_visible(player.is_alive());
        }
        if let Some(ring) = self.reach_ring.as_mut() {
            // A blow lands on whatever the ring touches.
            let radius = PLAYER_RADIUS + player.stats().melee_range;
            ring.set_scale(Vector3::new(radius, 1.0, radius));
            ring.set_position(Vector3::new(x, 0.05, y));
            ring.set_visible(self.attacking && player.is_alive());
        }
        if let Some(status) = self.status.as_mut() {
            let text = if player.is_alive() {
                let fishing = self.fishing.map_or(String::new(), |p| format!("     Fishing {p}%"));
                let searching =
                    self.searching.map_or(String::new(), |p| format!("     Searching {p}%"));
                format!(
                    "Hit points {} / {}{fishing}{searching}",
                    player.hit_points(),
                    player.stats().hit_points
                )
            } else {
                let touching = self.touch.as_ref().is_some_and(TouchControls::is_enabled);
                let how = if touching { "Tap Start over." } else { "Press Enter to start over." };
                format!("You are dead. {how}")
            };
            let errand = self.quest.as_ref().map_or(String::new(), Quest::describe);
            status.set_text(&format!(
                "{errand}
Depth {}   {}     {text}     {}
Carrying {}     {}     Search {}%",
                self.depth + 1,
                standing(player),
                fitness(player),
                load(player),
                money(player.coins()),
                player.search().percent() as u32
            ));
        }
        // The window says it all while open, and lies where the notice would.
        let trading = self.trading();
        let trader = self.visits.trader();
        if let Some(figure) = self.trader_figure.as_mut() {
            figure.set_visible(trader.is_some());
            if let Some(trader) = trader {
                let (tx, ty) = trader.position();
                figure.set_position(Vector3::new(tx, 0.0, ty));
            }
        }
        if let Some(notice) = self.notice.as_mut() {
            notice.set_visible(trader.is_some() && !trading);
            if let (Some(trader), Some(left)) = (trader, self.visits.leaves_in()) {
                let (tx, ty) = trader.position();
                let whereabouts = if trader.in_reach(map, player) {
                    "at hand   O: trade".to_string()
                } else {
                    let away = (tx - x).hypot(ty - y).round();
                    format!("{away} tiles {}", bearing(tx - x, ty - y))
                };
                let stays = left.ceil();
                notice.set_text(&format!(
                    "A trader is visiting: {whereabouts}   (stays {stays} s more)"
                ));
            }
        }

        let tagged = self.label.as_ref().is_some_and(|label| label.is_visible());
        // Enemies near the player, with how far off they are.
        let mut near: Vec<(f32, Focus)> = Vec::new();
        for (enemy, figure) in self.horde.enemies().iter().zip(&mut self.enemy_figures) {
            let (ex, ey) = enemy.position();
            // Never wider than the body, however big.
            let (width, height) = match enemy.build() {
                Build::Small => (0.75, 0.65),
                Build::Medium => (0.95, 1.0),
                Build::Large => (1.0, 1.75),
            };
            let tall = ENEMY_HEIGHT * height;
            // Sunk in water in proportion to its height.
            let low = sink(enemy.tile()) * tall / PLAYER_HEIGHT;
            figure.root.set_position(Vector3::new(ex, -low, ey));
            figure.cone.set_scale(Vector3::new(width, tall / ENEMY_HEIGHT, width));
            figure.cone.set_position(Vector3::new(0.0, tall / 2.0, 0.0));
            if let Some(paint) = self.enemy_paint.as_ref() {
                let mood = usize::from(enemy.mood() == Mood::Chasing);
                figure.cone.set_material_override(&paint[mood].clone().upcast::<Material>());
            }
            // What it has left shows once it is hurt.
            let share = enemy.hit_points() as f32 / enemy.stats().hit_points as f32;
            figure.bar.set_visible(share < 1.0);
            figure.bar.set_position(Vector3::new(0.0, tall + 0.2, 0.0));
            // Shrinking towards the left.
            figure.fill.set_scale(Vector3::new(share, 1.0, 1.0));
            figure.fill.set_position(Vector3::new(BAR_WIDTH * (share - 1.0) / 2.0, 0.0, 0.0));
            figure.tag.set_visible(tagged);
            figure.tag.set_position(Vector3::new(0.0, tall + 0.6, 0.0));
            figure.tag.set_text(&enemy.strength().to_string());
            let yields = give_way(enemy.strength(), player.strength());
            figure.tag.set_modulate(if yields >= 1.0 {
                Color::from_rgb(0.4, 1.0, 0.4) // no match for the player
            } else if yields <= 0.0 {
                Color::from_rgb(1.0, 0.6, 0.1) // not to be budged
            } else {
                Color::from_rgb(1.0, 1.0, 1.0)
            });
            let away = (ex - x).hypot(ey - y);
            if away < ENEMY_NEAR {
                // The room around one grows as it comes near, not all at once.
                let radius = ENEMY_REVEAL * (ENEMY_NEAR - away).min(1.0);
                near.push((away, Focus { position: Vector3::new(ex, 0.0, ey), radius }));
            }
        }
        // A trader is kept in sight like an enemy.
        if let Some(trader) = self.visits.trader() {
            let (tx, ty) = trader.position();
            let away = (tx - x).hypot(ty - y);
            if away < ENEMY_NEAR {
                let radius = ENEMY_REVEAL * (ENEMY_NEAR - away).min(1.0);
                near.push((away, Focus { position: Vector3::new(tx, 0.0, ty), radius }));
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Critters and items come after the enemies, there being only so many
        // places that can be kept in sight.
        let mut small: Vec<(f32, Focus)> = Vec::new();
        let mut keep_in_sight = |(sx, sy): (f32, f32)| {
            let away = (sx - x).hypot(sy - y);
            if away < ENEMY_NEAR {
                let radius = SMALL_REVEAL * (ENEMY_NEAR - away).min(1.0);
                small.push((away, Focus { position: Vector3::new(sx, 0.0, sy), radius }));
            }
        };
        for (critter, figure) in self.flock.critters().iter().zip(&mut self.critter_figures) {
            let (cx, cy) = critter.position();
            let low = sink(critter.tile()) * 0.4;
            figure.root.set_position(Vector3::new(cx, -low, cy));
            // Facing the way it goes, or went last.
            let (dx, dy) = critter.heading();
            if (dx, dy) != (0.0, 0.0) {
                figure.model.set_rotation(Vector3::new(0.0, dx.atan2(dy), 0.0));
            }
            if let Some(paint) = self.critter_paint.as_ref() {
                let which = match critter.temper() {
                    Temper::Pottering | Temper::Wary => 0,
                    Temper::Bolting => 1,
                    Temper::Winded => 2,
                };
                for part in &mut figure.parts {
                    part.set_material_override(&paint[which].clone().upcast::<Material>());
                }
            }
            let share = critter.hit_points() as f32 / critter.stats().hit_points as f32;
            figure.bar.set_visible(share < 1.0);
            figure.fill.set_scale(Vector3::new(share, 1.0, 1.0));
            figure.fill.set_position(Vector3::new(
                SMALL_BAR_WIDTH * (share - 1.0) / 2.0,
                0.0,
                0.0,
            ));
            keep_in_sight((cx, cy));
        }
        for (pile, (figure, height)) in self.ground.piles().iter().zip(&mut self.item_figures) {
            let tile = pile.tile();
            // Out of sight under rubble.
            let buried = !map.is_passable(tile);
            figure.set_visible(!buried);
            // Afloat, if it lies in water.
            let low = if map.cover(tile).is_some_and(Cover::is_water) { WATER_DROP } else { 0.0 };
            let (px, py) = pile.at;
            figure.set_position(Vector3::new(px, *height - low, py));
            if !buried {
                keep_in_sight(pile.at);
            }
        }
        small.sort_by(|a, b| a.0.total_cmp(&b.0));

        // None of it when seeing through is turned off.
        let mut foci = Vec::new();
        if self.reveal_radius > 0.0 {
            let position = Vector3::new(x, 0.0, y);
            foci.push(Focus { position, radius: self.reveal_radius });
            foci.extend(near.into_iter().chain(small).map(|(_, focus)| focus));
        }
        let props = self.prop_materials.iter_mut().map(|(_, material)| material);
        for material in self.wall_material.iter_mut().chain(props) {
            cutaway::reveal(material, &foci);
        }
        self.list_inventory();
        if let (Some(window), Some(trader), Some(player)) =
            (self.trade_window.as_mut(), self.visits.trader(), self.player.as_ref())
            && window.is_open()
        {
            window.show(trader, player);
        }
    }

    fn place_camera(&mut self) {
        if let (true, Some(player)) = (self.following, self.player.as_ref()) {
            let (x, y) = player.position();
            self.focus = Vector3::new(x, 0.0, y);
        }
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

    /// Makes the materials of everything that gets out of the player's way.
    fn add_cutaways(&mut self) {
        let material = |(r, g, b)| cutaway::material(Color::from_rgb(r, g, b), CAMERA_PITCH);
        self.wall_material = Some(material(WALL_COLOR));
        self.solid_wall_material = Some(material(WALL_COLOR));
        self.prop_materials = PROP_KINDS
            .into_iter()
            .map(|kind| (kind, material(prop_color(kind))))
            .collect();
    }

    /// Adds the figure of a prop, standing in the middle of its footprint.
    fn draw_prop(&self, prop: &Prop, holder: &mut Gd<Node3D>) {
        let Some((_, material)) = self.prop_materials.iter().find(|(kind, _)| *kind == prop.kind)
        else {
            return;
        };
        let x = prop.corner.x as f32 + (prop.width - 1) as f32 / 2.0;
        let z = prop.corner.y as f32 + (prop.depth - 1) as f32 / 2.0;
        // Each part with the height of its middle.
        for (mesh, y) in prop_parts(prop) {
            let mut part = MeshInstance3D::new_alloc();
            part.set_mesh(&mesh.upcast::<Mesh>());
            part.set_material_override(&material.clone().upcast::<Material>());
            part.set_position(Vector3::new(x, y, z));
            cutaway::only_in_front(&mut part, prop.width as f32);
            holder.add_child(&part);
        }
        // Stays put when the rest is cut away, to show what is in the way.
        let (r, g, b) = prop_color(prop.kind);
        let mut paint = StandardMaterial3D::new_gd();
        paint.set_albedo(Color::from_rgb(r * 0.55, g * 0.55, b * 0.55));
        paint.set_flag(Flags::DONT_RECEIVE_SHADOWS, true);
        let mut slab = BoxMesh::new_gd();
        let (width, depth) = (prop.width as f32 - 0.1, prop.depth as f32 - 0.1);
        slab.set_size(Vector3::new(width, PLINTH_HEIGHT, depth));
        slab.set_material(&paint.upcast::<Material>());
        let mut plinth = MeshInstance3D::new_alloc();
        plinth.set_mesh(&slab);
        plinth.set_position(Vector3::new(x, PLINTH_HEIGHT / 2.0, z));
        holder.add_child(&plinth);
    }

    fn add_avatar(&mut self) {
        let mut material = StandardMaterial3D::new_gd();
        material.set_albedo(Color::from_rgb(0.95, 0.85, 0.15));
        // A wall that is cut away from sight still casts its shadow.
        material.set_flag(Flags::DONT_RECEIVE_SHADOWS, true);
        let mut mesh = CapsuleMesh::new_gd();
        mesh.set_radius(PLAYER_RADIUS);
        mesh.set_height(PLAYER_HEIGHT);
        mesh.set_material(&material);
        let mut avatar = MeshInstance3D::new_alloc();
        avatar.set_mesh(&mesh);
        self.base_mut().add_child(&avatar);
        self.avatar = Some(avatar);
    }

    fn add_reach_ring(&mut self) {
        let mut material = StandardMaterial3D::new_gd();
        material.set_albedo(Color::from_rgba(1.0, 0.95, 0.6, 0.7));
        material.set_shading_mode(ShadingMode::UNSHADED);
        material.set_transparency(Transparency::ALPHA);
        material.set_flag(Flags::DISABLE_DEPTH_TEST, true);
        // Of radius 1, to be scaled to the reach.
        let mut mesh = TorusMesh::new_gd();
        mesh.set_inner_radius(0.94);
        mesh.set_outer_radius(1.0);
        mesh.set_material(&material);
        let mut ring = MeshInstance3D::new_alloc();
        ring.set_mesh(&mesh);
        ring.set_visible(false);
        self.base_mut().add_child(&ring);
        self.reach_ring = Some(ring);
    }

    /// Sends up the damage of each blow from where it landed, and sees to the
    /// figures of the dead.
    fn show_blows(&mut self, blows: &[Blow]) {
        for blow in blows {
            let color = if blow.target == Target::Player {
                Color::from_rgb(1.0, 0.25, 0.2)
            } else {
                Color::from_rgb(1.0, 0.9, 0.3)
            };
            let size = if blow.fatal { 112 } else { 80 };
            self.float(blow.at, &blow.damage.to_string(), color, size);
            if blow.fatal {
                match blow.target {
                    Target::Player => godot_print!("You die."),
                    Target::Enemy => godot_print!("An enemy falls."),
                    Target::Critter => godot_print!("A critter drops, leaving meat."),
                }
            }
        }
        if blows.iter().any(|blow| blow.fatal) {
            self.sync_figures();
            self.sync_small_figures();
        }
    }

    /// Tells of the experience the blows brought in, and of the level reached,
    /// if it is a new one.
    fn show_experience(&mut self, blows: &[Blow], climbed: Option<u32>) {
        let Some((x, mut top)) = self.player.as_ref().map(Player::position) else {
            return;
        };
        for blow in blows.iter().filter(|blow| blow.experience > 0) {
            // Just above the damage of the blow that earned it.
            let (kill_x, kill_y) = blow.at;
            let above = kill_y - EXPERIENCE_ABOVE;
            let text = format!("+{} xp", blow.experience);
            self.float((kill_x, above), &text, Color::from_rgb(0.5, 0.8, 1.0), 64);
            top = top.min(above);
        }
        if let Some(level) = climbed {
            godot_print!("You reach level {level}.");
            // Further up the screen than all of that.
            let gold = Color::from_rgb(1.0, 0.75, 0.15);
            self.float((x, top - LEVEL_ABOVE), &format!("Level {level}!"), gold, 128);
            self.draw(); // for the attack in the help text
        }
    }

    /// Tells of the player getting better at swimming, or worn out, since
    /// `before` (how well they swam and whether they were exhausted).
    fn show_exertion(&mut self, before: Option<(u32, bool)>) {
        let (Some((was, was_tired)), Some(player)) = (before, self.player.as_ref()) else {
            return;
        };
        let (now, tired, at) = (player.swimming(), player.is_exhausted(), player.position());
        if now > was {
            godot_print!("You swim better now (level {now}).");
            self.float(at, &format!("Swimming {now}!"), Color::from_rgb(0.4, 0.9, 1.0), 96);
        }
        if tired && !was_tired {
            godot_print!("You are exhausted.");
            self.float(at, "exhausted", Color::from_rgb(1.0, 0.6, 0.2), 80);
        }
    }

    /// Sends a short text up from a spot on the floor.
    fn float(&mut self, at: (f32, f32), text: &str, color: Color, size: i32) {
        let mut label = Label3D::new_alloc();
        label.set_billboard_mode(BillboardMode::ENABLED);
        label.set_draw_flag(DrawFlags::DISABLE_DEPTH_TEST, true);
        label.set_font_size(size);
        label.set_outline_size(20);
        label.set_pixel_size(0.008);
        label.set_text(text);
        label.set_modulate(color);
        // Above the heads, clear of the health bars.
        let from = Vector3::new(at.0, FLOAT_FROM, at.1);
        label.set_position(from);
        self.base_mut().add_child(&label);
        self.floaters.push(Floater { label, color, from, age: 0.0 });
    }

    /// Lifts and fades the texts sent up, dropping the spent ones.
    fn animate_floaters(&mut self, delta: f32) {
        self.floaters.retain_mut(|floater| {
            floater.age += delta;
            let share = floater.age / FLOAT_TIME;
            if share >= 1.0 {
                floater.label.queue_free();
                return false;
            }
            floater.label.set_position(floater.from + Vector3::UP * (FLOAT_RISE * share));
            let alpha = 1.0 - share * share;
            let color = floater.color;
            floater.label.set_modulate(Color::from_rgba(color.r, color.g, color.b, alpha));
            floater.label.set_outline_modulate(Color::from_rgba(0.0, 0.0, 0.0, alpha));
            true
        });
    }

    fn clear_floaters(&mut self) {
        for mut floater in self.floaters.drain(..) {
            floater.label.queue_free();
        }
    }

    fn add_inventory_panel(&mut self) {
        let mut style = StyleBoxFlat::new_gd();
        style.set_bg_color(Color::from_rgba(0.03, 0.03, 0.05, 0.82));
        style.set_content_margin_all(12.0);
        let mut panel = Label::new_alloc();
        panel.add_theme_stylebox_override("normal", &style);
        panel.set_visible(false);
        let mut layer = CanvasLayer::new_alloc();
        layer.add_child(&panel);
        // In the top right corner, opposite the help.
        panel.set_anchors_and_offsets_preset(LayoutPreset::TOP_RIGHT);
        panel.set_h_grow_direction(GrowDirection::BEGIN);
        panel.set_offset(Side::RIGHT, -10.0);
        panel.set_offset(Side::TOP, 8.0);
        self.base_mut().add_child(&layer);
        self.inventory_panel = Some(panel);
    }

    fn add_trade_window(&mut self) {
        let window = TradeWindow::new();
        self.base_mut().add_child(window.layer());
        self.trade_window = Some(window);
    }

    /// A robed figure with a hat and a pack, unlike anything that fights.
    fn add_trader_figure(&mut self) {
        let mut root = Node3D::new_alloc();
        let mut add = |mesh: Gd<PrimitiveMesh>, color: (f32, f32, f32), position: Vector3| {
            let mut part = MeshInstance3D::new_alloc();
            part.set_mesh(&mesh);
            part.set_material_override(&figure_paint(color).upcast::<Material>());
            part.set_position(position);
            root.add_child(&part);
        };
        let cone = |bottom: f32, top: f32, height: f32| -> Gd<PrimitiveMesh> {
            let mut mesh = CylinderMesh::new_gd();
            mesh.set_bottom_radius(bottom);
            mesh.set_top_radius(top);
            mesh.set_height(height);
            mesh.upcast()
        };
        let robe = (0.46, 0.22, 0.72);
        add(cone(TRADER_RADIUS, 0.2, 0.85), robe, Vector3::new(0.0, 0.43, 0.0));
        let mut head = SphereMesh::new_gd();
        head.set_radius(0.17);
        head.set_height(0.34);
        add(head.upcast(), (0.9, 0.7, 0.52), Vector3::new(0.0, 1.0, 0.0));
        add(cone(0.38, 0.04, 0.24), (0.2, 0.62, 0.58), Vector3::new(0.0, 1.22, 0.0));
        let mut pack = BoxMesh::new_gd();
        pack.set_size(Vector3::new(0.32, 0.5, 0.34));
        add(pack.upcast(), (0.62, 0.45, 0.2), Vector3::new(0.34, 0.5, -0.08));
        let mut name = Label3D::new_alloc();
        name.set_billboard_mode(BillboardMode::ENABLED);
        name.set_draw_flag(DrawFlags::DISABLE_DEPTH_TEST, true);
        name.set_font_size(56);
        name.set_outline_size(16);
        name.set_pixel_size(0.008);
        name.set_text("Trader");
        name.set_modulate(Color::from_rgb(0.85, 0.72, 1.0));
        name.set_position(Vector3::new(0.0, 1.7, 0.0));
        root.add_child(&name);
        root.set_visible(false);
        self.base_mut().add_child(&root);
        self.trader_figure = Some(root);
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
        // Along the bottom, where it stays when the help is hidden.
        let mut status = Label::new_alloc();
        status.add_theme_font_size_override("font_size", 24);
        status.add_theme_constant_override("outline_size", 6);
        status.add_theme_color_override("font_outline_color", Color::BLACK);
        layer.add_child(&status);
        status.set_anchors_and_offsets_preset(LayoutPreset::BOTTOM_LEFT);
        status.set_v_grow_direction(GrowDirection::BEGIN);
        status.set_offset(Side::LEFT, 12.0);
        status.set_offset(Side::BOTTOM, -10.0);
        // Just above that: the status is three lines tall.
        let mut notice = Label::new_alloc();
        notice.add_theme_font_size_override("font_size", 20);
        notice.add_theme_constant_override("outline_size", 6);
        notice.add_theme_color_override("font_outline_color", Color::BLACK);
        notice.add_theme_color_override("font_color", Color::from_rgb(0.85, 0.72, 1.0));
        notice.set_visible(false);
        layer.add_child(&notice);
        notice.set_anchors_and_offsets_preset(LayoutPreset::BOTTOM_LEFT);
        notice.set_v_grow_direction(GrowDirection::BEGIN);
        notice.set_offset(Side::LEFT, 12.0);
        notice.set_offset(Side::BOTTOM, -124.0);
        self.notice = Some(notice);
        self.base_mut().add_child(&layer);
        self.label = Some(label);
        self.status = Some(status);
    }
}

/// The nodes showing one enemy.
struct Figure {
    /// Stands where the enemy does and holds the rest.
    root: Gd<Node3D>,
    cone: Gd<MeshInstance3D>,
    /// Its strength in figures, shown along with the help.
    tag: Gd<Label3D>,
    /// What it has left, shown once it is hurt, and the part of it that shrinks.
    bar: Gd<Node3D>,
    fill: Gd<MeshInstance3D>,
}

/// The nodes showing one critter.
struct CritterFigure {
    /// Stands where the critter does and holds the rest.
    root: Gd<Node3D>,
    /// Turns to face the way it goes.
    model: Gd<Node3D>,
    /// Its body and head, to be painted.
    parts: [Gd<MeshInstance3D>; 2],
    /// What it has left, shown once it is hurt, and the part of it that shrinks.
    bar: Gd<Node3D>,
    fill: Gd<MeshInstance3D>,
}

impl CritterFigure {
    fn new() -> Self {
        let blob = |radius: f32, position: Vector3, scale: Vector3| {
            let mut mesh = SphereMesh::new_gd();
            mesh.set_radius(radius);
            mesh.set_height(2.0 * radius);
            mesh.set_radial_segments(12);
            mesh.set_rings(6);
            let mut part = MeshInstance3D::new_alloc();
            part.set_mesh(&mesh);
            part.set_position(position);
            part.set_scale(scale);
            part
        };
        // Facing along Z.
        let body = Vector3::new(0.0, 0.17, -0.04);
        let parts = [
            blob(0.2, body, Vector3::new(0.9, 0.8, 1.15)),
            blob(0.11, Vector3::new(0.0, 0.27, 0.2), Vector3::ONE),
        ];
        let mut model = Node3D::new_alloc();
        for part in &parts {
            model.add_child(part);
        }
        let mut bar = Node3D::new_alloc();
        bar.set_rotation_degrees(Vector3::new(-CAMERA_PITCH, 0.0, 0.0));
        bar.set_position(Vector3::new(0.0, 0.65, 0.0));
        let rim = 0.04;
        let back = Color::from_rgb(0.05, 0.02, 0.02);
        bar.add_child(&strip(SMALL_BAR_WIDTH + rim, SMALL_BAR_HEIGHT + rim, back, 1));
        let green = Color::from_rgb(0.3, 0.95, 0.3);
        let fill = strip(SMALL_BAR_WIDTH, SMALL_BAR_HEIGHT, green, 2);
        bar.add_child(&fill);
        let mut root = Node3D::new_alloc();
        root.add_child(&model);
        root.add_child(&bar);
        Self { root, model, parts, bar, fill }
    }
}

/// The compass direction of an offset in tiles, north being up the screen.
fn bearing(dx: f32, dy: f32) -> &'static str {
    const WAYS: [&str; 8] = [
        "east",
        "north-east",
        "north",
        "north-west",
        "west",
        "south-west",
        "south",
        "south-east",
    ];
    let turns = (-dy).atan2(dx) / std::f32::consts::TAU;
    WAYS[(turns * 8.0).round().rem_euclid(8.0) as usize]
}

/// Stacks in words, such as "3 spoon".
fn listing(stacks: &[Stack]) -> Array<GString> {
    stacks
        .iter()
        .map(|stack| GString::from(&format!("{} {}", stack.count(), stack.kind().name())))
        .collect()
}

/// A weight in grams, as kilograms.
pub(crate) fn kilograms(grams: u32) -> String {
    format!("{:.2} kg", f64::from(grams) / 1000.0)
}

/// The player's level, and how far they are towards the next.
fn standing(player: &Player) -> String {
    let experience = player.experience();
    let towards = match experience.progress() {
        Some((gathered, needed)) => format!("XP {gathered} / {needed}"),
        None => format!("XP {} (top level)", experience.total()),
    };
    format!("Level {}   {towards}", experience.level())
}

/// The player's stamina, and how well they swim.
fn fitness(player: &Player) -> String {
    let tired = match (player.is_exhausted(), player.is_winded()) {
        (true, _) => " (exhausted)",
        (false, true) => " (winded)",
        _ => "",
    };
    format!(
        "Stamina {} / {}{tired}   Swim {}",
        player.stamina().round(),
        player.stamina_capacity(),
        player.swimming()
    )
}

/// What the player carries against what they can.
pub(crate) fn load(player: &Player) -> String {
    format!(
        "{} of {}",
        kilograms(player.load()),
        kilograms(player.capacity())
    )
}

/// A pile of items lying on the floor, and the height of its middle. The shape
/// and colour go by what it is mostly made of.
fn item_figure(kind: &ItemKind) -> (Gd<MeshInstance3D>, f32) {
    let stuff = kind.materials().first().map(|part| part.material);
    let color = match stuff {
        Some(Stuff::Meat) => (0.9, 0.28, 0.34),
        Some(Stuff::Iron) => (0.36, 0.4, 0.5),
        Some(Stuff::Brass) => (0.98, 0.62, 0.08),
        Some(Stuff::Wood) => (0.45, 0.26, 0.1),
        Some(Stuff::Leather) => (0.3, 0.12, 0.1),
        Some(Stuff::Silver) => (0.82, 0.86, 0.94),
        Some(Stuff::Gold) => (1.0, 0.82, 0.12),
        Some(Stuff::Gem) => (0.9, 0.1, 0.35),
        // A map is parchment.
        None if kind.is_chart() => (0.93, 0.85, 0.6),
        None => (0.82, 0.82, 0.86),
    };
    let size = match stuff {
        Some(Stuff::Wood) => Vector3::new(0.55, 0.09, 0.16),
        Some(Stuff::Leather) => Vector3::new(0.42, 0.05, 0.1),
        Some(Stuff::Brass) => Vector3::new(0.16, 0.1, 0.16),
        None => Vector3::new(0.18, 0.14, 0.18),
        _ => Vector3::new(0.32, 0.14, 0.22),
    };
    // What does not stack is bulky, and stands as a drum.
    let (mesh, height): (Gd<PrimitiveMesh>, f32) = if kind.stacks() {
        let mut mesh = BoxMesh::new_gd();
        mesh.set_size(size);
        (mesh.upcast(), size.y)
    } else {
        let mut mesh = CylinderMesh::new_gd();
        mesh.set_top_radius(0.3);
        mesh.set_bottom_radius(0.22);
        mesh.set_height(0.36);
        (mesh.upcast(), 0.36)
    };
    let mut figure = MeshInstance3D::new_alloc();
    figure.set_mesh(&mesh);
    figure.set_material_override(&figure_paint(color).upcast::<Material>());
    figure.set_rotation_degrees(Vector3::new(0.0, 30.0, 0.0));
    (figure, height / 2.0)
}

/// A red X lying on the ground at `pos`, for where a map says something is
/// buried, with a pin standing over it that shows through walls and rubble.
fn x_mark(pos: TilePos) -> Gd<Node3D> {
    let mut paint = figure_paint((0.9, 0.12, 0.08));
    paint.set_shading_mode(ShadingMode::UNSHADED);
    let mut root = Node3D::new_alloc();
    for degrees in [45.0, -45.0] {
        let mut bar = BoxMesh::new_gd();
        bar.set_size(Vector3::new(0.9, 0.05, 0.16));
        let mut part = MeshInstance3D::new_alloc();
        part.set_mesh(&bar.upcast::<Mesh>());
        part.set_material_override(&paint.clone().upcast::<Material>());
        part.set_rotation_degrees(Vector3::new(0.0, degrees, 0.0));
        root.add_child(&part);
    }
    // The pin: a stem and a round head, drawn over whatever is in front.
    let mut pin_paint = figure_paint((1.0, 0.2, 0.1));
    pin_paint.set_shading_mode(ShadingMode::UNSHADED);
    pin_paint.set_flag(Flags::DISABLE_DEPTH_TEST, true);
    pin_paint.set_render_priority(20);
    let mut stem = CylinderMesh::new_gd();
    stem.set_top_radius(0.035);
    stem.set_bottom_radius(0.035);
    stem.set_height(PIN_HEIGHT);
    let mut stem_part = MeshInstance3D::new_alloc();
    stem_part.set_mesh(&stem.upcast::<Mesh>());
    stem_part.set_material_override(&pin_paint.clone().upcast::<Material>());
    stem_part.set_position(Vector3::new(0.0, PIN_HEIGHT / 2.0, 0.0));
    root.add_child(&stem_part);
    let mut head = SphereMesh::new_gd();
    head.set_radius(PIN_HEAD);
    head.set_height(PIN_HEAD * 2.0);
    let mut head_part = MeshInstance3D::new_alloc();
    head_part.set_mesh(&head.upcast::<Mesh>());
    head_part.set_material_override(&pin_paint.upcast::<Material>());
    head_part.set_position(Vector3::new(0.0, PIN_HEIGHT + PIN_HEAD, 0.0));
    root.add_child(&head_part);
    root.set_position(Vector3::new(pos.x as f32, 0.05, pos.y as f32));
    root
}

/// How tall the pin over a marked hoard stands, and how big its head is.
const PIN_HEIGHT: f32 = 1.5;
const PIN_HEAD: f32 = 0.2;

/// A patch of dug earth at `pos`.
fn turned_earth(pos: TilePos) -> Gd<Node3D> {
    let mut disc = CylinderMesh::new_gd();
    disc.set_top_radius(0.36);
    disc.set_bottom_radius(0.36);
    disc.set_height(0.04);
    let mut part = MeshInstance3D::new_alloc();
    part.set_mesh(&disc.upcast::<Mesh>());
    part.set_material_override(&figure_paint((0.26, 0.17, 0.1)).upcast::<Material>());
    let mut root = Node3D::new_alloc();
    root.add_child(&part);
    root.set_position(Vector3::new(pos.x as f32, 0.03, pos.y as f32));
    root
}

/// Paint for something that moves or lies about. Walls cut away from sight still
/// cast their shadows, which these are not to take.
fn figure_paint((r, g, b): (f32, f32, f32)) -> Gd<StandardMaterial3D> {
    let mut paint = StandardMaterial3D::new_gd();
    paint.set_albedo(Color::from_rgb(r, g, b));
    paint.set_flag(Flags::DONT_RECEIVE_SHADOWS, true);
    paint
}

/// A flat strip that shows through everything, those of higher `priority` over
/// the others.
fn strip(width: f32, height: f32, color: Color, priority: i32) -> Gd<MeshInstance3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_albedo(color);
    material.set_shading_mode(ShadingMode::UNSHADED);
    material.set_transparency(Transparency::ALPHA);
    material.set_flag(Flags::DISABLE_DEPTH_TEST, true);
    material.set_render_priority(priority);
    let mut mesh = QuadMesh::new_gd();
    mesh.set_size(Vector2::new(width, height));
    mesh.set_material(&material);
    let mut strip = MeshInstance3D::new_alloc();
    strip.set_mesh(&mesh);
    strip
}

/// A short text, such as damage done, rising from where it happened.
struct Floater {
    label: Gd<Label3D>,
    color: Color,
    from: Vector3,
    /// Seconds it has been up.
    age: f32,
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

fn prop_color(kind: PropKind) -> (f32, f32, f32) {
    match kind {
        PropKind::Pillar => (0.66, 0.64, 0.58),
        PropKind::Statue => (0.30, 0.56, 0.44),
        PropKind::Boulder => (0.46, 0.37, 0.31),
        PropKind::Shelf => (0.52, 0.32, 0.14),
    }
}

/// The shapes making up a prop, each with the height of its middle. All of it
/// stands taller than the player.
fn prop_parts(prop: &Prop) -> Vec<(Gd<PrimitiveMesh>, f32)> {
    let cuboid = |width: f32, height: f32, depth: f32| {
        let mut mesh = BoxMesh::new_gd();
        mesh.set_size(Vector3::new(width, height, depth));
        mesh.upcast::<PrimitiveMesh>()
    };
    match prop.kind {
        PropKind::Pillar => {
            let mut shaft = CylinderMesh::new_gd();
            shaft.set_top_radius(0.38);
            shaft.set_bottom_radius(0.46);
            shaft.set_height(2.2);
            vec![(shaft.upcast(), 1.1)]
        }
        PropKind::Statue => {
            let mut figure = CapsuleMesh::new_gd();
            figure.set_radius(0.24);
            figure.set_height(1.4);
            vec![(cuboid(0.9, 0.5, 0.9), 0.25), (figure.upcast(), 1.2)]
        }
        PropKind::Boulder => {
            let mut rock = SphereMesh::new_gd();
            rock.set_radius(0.98);
            rock.set_height(1.8);
            rock.set_radial_segments(9);
            rock.set_rings(5);
            // Sunk a little into the floor.
            vec![(rock.upcast(), 0.75)]
        }
        PropKind::Shelf => {
            let (width, depth) = (prop.width as f32 - 0.1, prop.depth as f32 - 0.1);
            vec![(cuboid(width, 1.7, depth), 0.85)]
        }
    }
}

/// One box per tile, drawn as a single batch.
fn batch(tiles: &[TilePos], height: f32, y: f32, color: Color) -> Gd<MultiMeshInstance3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_albedo(color);
    instances(tiles, Vector3::new(1.0, height, 1.0), y, &material)
}

/// A box of the given size and material for each listed tile, centred at height
/// `y`.
fn instances<M: Inherits<Material>>(
    tiles: &[TilePos],
    size: Vector3,
    y: f32,
    material: &Gd<M>,
) -> Gd<MultiMeshInstance3D> {
    let origins: Vec<Vector3> =
        tiles.iter().map(|pos| Vector3::new(pos.x as f32, y, pos.y as f32)).collect();
    boxes(&origins, size, material)
}

/// A box of the given size and material centred on each of `origins`.
fn boxes<M: Inherits<Material>>(
    origins: &[Vector3],
    size: Vector3,
    material: &Gd<M>,
) -> Gd<MultiMeshInstance3D> {
    let mut mesh = BoxMesh::new_gd();
    mesh.set_size(size);
    mesh.set_material(&material.clone().upcast::<Material>());

    let mut multimesh = MultiMesh::new_gd();
    multimesh.set_transform_format(TransformFormat::TRANSFORM_3D);
    multimesh.set_mesh(&mesh);
    multimesh.set_instance_count(origins.len() as i32);
    for (index, &origin) in (0..).zip(origins) {
        multimesh.set_instance_transform(index, Transform3D::new(Basis::IDENTITY, origin));
    }

    let mut instance = MultiMeshInstance3D::new_alloc();
    instance.set_multimesh(&multimesh);
    instance
}

/// How the player comes to another level.
#[derive(Debug, Clone, Copy)]
enum Arrival {
    /// By the stairs that lead this way, so out at the other end of them.
    Stairs(Way),
    /// Through a chasm, to land about where they went over.
    Fall,
}

impl Arrival {
    /// Where on `map` the `player` comes out.
    fn spot(self, map: &Map, player: &Player) -> TilePos {
        let (x, y) = player.position();
        match self {
            Self::Stairs(Way::Down) => map.stairs_up(),
            Self::Stairs(Way::Up) => map.stairs_down(),
            Self::Fall => map.landing_near(x, y),
        }
        .unwrap_or_else(|| Player::spawn(map).tile())
    }
}

/// A part of a figure at `at`.
fn part<M: Inherits<Mesh>>(mesh: Gd<M>, color: (f32, f32, f32), at: Vector3) -> Gd<MeshInstance3D> {
    let mut part = MeshInstance3D::new_alloc();
    part.set_mesh(&mesh.upcast::<Mesh>());
    part.set_material_override(&figure_paint(color).upcast::<Material>());
    part.set_position(at);
    part
}

fn block(width: f32, height: f32, depth: f32) -> Gd<BoxMesh> {
    let mut mesh = BoxMesh::new_gd();
    mesh.set_size(Vector3::new(width, height, depth));
    mesh
}

fn drum(bottom: f32, top: f32, height: f32) -> Gd<CylinderMesh> {
    let mut mesh = CylinderMesh::new_gd();
    mesh.set_bottom_radius(bottom);
    mesh.set_top_radius(top);
    mesh.set_height(height);
    mesh
}

fn ball(radius: f32) -> Gd<SphereMesh> {
    let mut mesh = SphereMesh::new_gd();
    mesh.set_radius(radius);
    mesh.set_height(radius * 2.0);
    mesh
}

/// A name standing over a figure.
fn name_tag(text: &str, height: f32) -> Gd<Label3D> {
    let mut name = Label3D::new_alloc();
    name.set_billboard_mode(BillboardMode::ENABLED);
    name.set_draw_flag(DrawFlags::DISABLE_DEPTH_TEST, true);
    // The mark is bigger than a name, to catch the eye from afar.
    name.set_font_size(if text == "!" { 112 } else { 72 });
    name.set_outline_size(22);
    name.set_pixel_size(0.008);
    name.set_text(text);
    name.set_modulate(Color::from_rgb(1.0, 0.9, 0.45));
    name.set_position(Vector3::new(0.0, height, 0.0));
    name
}

fn standing_at(pos: TilePos) -> Gd<Node3D> {
    let mut root = Node3D::new_alloc();
    root.set_position(Vector3::new(pos.x as f32, 0.0, pos.y as f32));
    root
}

/// One of the things to gather, lying on the floor.
fn goods_figure(goods: Goods, pos: TilePos) -> Gd<Node3D> {
    let mut root = standing_at(pos);
    let up = |y| Vector3::new(0.0, y, 0.0);
    match goods {
        Goods::Glowcaps => {
            root.add_child(&part(drum(0.07, 0.05, 0.22), (0.85, 0.85, 0.75), up(0.11)));
            root.add_child(&part(drum(0.2, 0.04, 0.16), (0.3, 1.0, 0.7), up(0.28)));
        }
        Goods::Ledgers => {
            root.add_child(&part(block(0.34, 0.12, 0.44), (0.55, 0.12, 0.1), up(0.08)));
            root.add_child(&part(block(0.3, 0.06, 0.4), (0.95, 0.9, 0.75), up(0.17)));
        }
        Goods::Shards => {
            root.add_child(&part(drum(0.14, 0.0, 0.4), (0.35, 0.75, 1.0), up(0.2)));
        }
        Goods::Bells => {
            root.add_child(&part(drum(0.18, 0.08, 0.24), (0.95, 0.7, 0.15), up(0.12)));
            root.add_child(&part(ball(0.06), (0.95, 0.7, 0.15), up(0.28)));
        }
    }
    root.add_child(&name_tag("!", 0.8));
    root
}

/// Who or what the things are brought to.
fn receiver_figure(to: Receiver, pos: TilePos) -> Gd<Node3D> {
    let mut root = standing_at(pos);
    let up = |y| Vector3::new(0.0, y, 0.0);
    match to {
        Receiver::Handcart => {
            root.add_child(&part(block(0.8, 0.26, 0.55), (0.52, 0.33, 0.16), up(0.4)));
            for side in [-0.3, 0.3] {
                let mut wheel = part(drum(0.2, 0.2, 0.08), (0.2, 0.17, 0.15), Vector3::new(side, 0.2, 0.3));
                wheel.set_rotation_degrees(Vector3::new(90.0, 0.0, 0.0));
                root.add_child(&wheel);
            }
            root.add_child(&part(block(0.5, 0.06, 0.06), (0.4, 0.26, 0.12), Vector3::new(0.6, 0.45, 0.0)));
        }
        Receiver::Scholar => {
            root.add_child(&part(drum(0.28, 0.16, 0.75), (0.15, 0.35, 0.65), up(0.38)));
            root.add_child(&part(ball(0.16), (0.9, 0.72, 0.55), up(0.9)));
            root.add_child(&part(drum(0.2, 0.2, 0.08), (0.12, 0.2, 0.4), up(1.06)));
        }
    }
    root.add_child(&name_tag(to.name(), 1.5));
    root
}

/// What opens the way down: a lever thrown over, or a thing that goes from its
/// stand once taken.
fn latch_figure(latch: Latch, pos: TilePos, done: bool) -> Gd<Node3D> {
    let mut root = standing_at(pos);
    let up = |y| Vector3::new(0.0, y, 0.0);
    let brass = (0.95, 0.75, 0.2);
    match latch {
        Latch::Lever => {
            root.add_child(&part(block(0.4, 0.2, 0.3), (0.45, 0.42, 0.4), up(0.1)));
            let lean: f32 = if done { 40.0 } else { -40.0 };
            let mut arm = Node3D::new_alloc();
            arm.set_position(up(0.2));
            arm.set_rotation_degrees(Vector3::new(0.0, 0.0, lean));
            arm.add_child(&part(block(0.08, 0.5, 0.08), (0.35, 0.25, 0.15), up(0.25)));
            arm.add_child(&part(ball(0.09), (0.85, 0.2, 0.15), up(0.55)));
            root.add_child(&arm);
        }
        Latch::Key | Latch::Seal => {
            root.add_child(&part(drum(0.2, 0.14, 0.4), (0.45, 0.42, 0.4), up(0.2)));
            if done {
                return root;
            }
            if latch == Latch::Key {
                root.add_child(&part(block(0.34, 0.06, 0.06), brass, up(0.45)));
                root.add_child(&part(drum(0.1, 0.1, 0.06), brass, Vector3::new(-0.2, 0.45, 0.0)));
            } else {
                root.add_child(&part(drum(0.16, 0.16, 0.08), brass, up(0.45)));
                root.add_child(&part(ball(0.06), (0.7, 0.15, 0.1), up(0.52)));
            }
        }
    }
    if !done {
        root.add_child(&name_tag("!", 1.1));
    }
    root
}

/// Iron bars across the way down.
fn bars_figure(pos: TilePos) -> Gd<Node3D> {
    let mut root = standing_at(pos);
    let iron = (0.28, 0.3, 0.36);
    for x in [-0.3, -0.1, 0.1, 0.3] {
        root.add_child(&part(block(0.07, 0.07, 1.0), iron, Vector3::new(x, 0.12, 0.0)));
    }
    for z in [-0.3, 0.3] {
        root.add_child(&part(block(0.9, 0.07, 0.07), iron, Vector3::new(0.0, 0.14, z)));
    }
    root
}

/// Steps climbing from the floor, pale towards the top.
fn stairs_up_figure(pos: TilePos) -> Gd<Node3D> {
    let mut holder = Node3D::new_alloc();
    let (x, z) = (pos.x as f32, pos.y as f32);
    holder.add_child(&batch(&[pos], FLOOR_DEPTH, -FLOOR_DEPTH / 2.0, Color::from_rgb(0.30, 0.28, 0.27)));
    let run = 1.0 / STAIR_STEPS as f32;
    for step in 0..STAIR_STEPS {
        let height = STAIR_RISE * (step + 1) as f32;
        let shade = 0.45 + 0.45 * (step + 1) as f32 / STAIR_STEPS as f32;
        let stone = figure_paint((shade, shade * 0.95, shade * 0.85));
        // Climbing to the north, away from whoever looks.
        let at = Vector3::new(x, height / 2.0, z + 0.5 - run * (step as f32 + 0.5));
        holder.add_child(&boxes(&[at], Vector3::new(0.9, height, run), &stone));
    }
    holder
}

/// Steps going down into the dark, within a stone kerb.
fn stairs_down_figure(pos: TilePos) -> Gd<Node3D> {
    let mut holder = Node3D::new_alloc();
    let (x, z) = (pos.x as f32, pos.y as f32);
    holder.add_child(&batch(&[pos], FLOOR_DEPTH, -CHASM_DROP, Color::from_rgb(0.05, 0.04, 0.04)));
    let run = 1.0 / STAIR_STEPS as f32;
    for step in 0..STAIR_STEPS {
        let top = -STAIR_RISE * (step + 1) as f32;
        let shade = 0.75 - 0.6 * (step + 1) as f32 / STAIR_STEPS as f32;
        let stone = figure_paint((shade, shade * 0.95, shade * 0.85));
        let at = Vector3::new(x, top - 0.1, z + 0.5 - run * (step as f32 + 0.5));
        holder.add_child(&boxes(&[at], Vector3::new(1.0, 0.2, run), &stone));
    }
    let kerb = figure_paint((0.66, 0.61, 0.54));
    let side = 0.5 - RIM_WIDTH / 2.0;
    let sides = [Vector3::new(x - side, 0.04, z), Vector3::new(x + side, 0.04, z)];
    holder.add_child(&boxes(&sides, Vector3::new(RIM_WIDTH, 0.08, 1.0), &kerb));
    let back = [Vector3::new(x, 0.04, z - side)];
    holder.add_child(&boxes(&back, Vector3::new(1.0, 0.08, RIM_WIDTH), &kerb));
    holder
}

/// A pale stone lip along every edge where a chasm meets anything else, its
/// face dropping into the dark.
fn chasm_rims(map: &Map) -> Gd<Node3D> {
    let mut stone = StandardMaterial3D::new_gd();
    stone.set_albedo(Color::from_rgb(0.66, 0.61, 0.54));
    stone.set_flag(Flags::DONT_RECEIVE_SHADOWS, true);
    // Edges running along `z` (to the east and west of a tile), and along `x`.
    let (mut along_z, mut along_x) = (Vec::new(), Vec::new());
    let inset = 0.5 - RIM_WIDTH / 2.0;
    let y = -RIM_DROP / 2.0;
    for (pos, cover) in map.covers() {
        if cover != Cover::Chasm {
            continue;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if map.is_chasm(pos.offset(dx, dy)) {
                continue;
            }
            let origin = Vector3::new(
                pos.x as f32 + dx as f32 * inset,
                y,
                pos.y as f32 + dy as f32 * inset,
            );
            if dx == 0 { along_x.push(origin) } else { along_z.push(origin) }
        }
    }
    let mut holder = Node3D::new_alloc();
    holder.add_child(&boxes(&along_z, Vector3::new(RIM_WIDTH, RIM_DROP, 1.0), &stone));
    holder.add_child(&boxes(&along_x, Vector3::new(1.0, RIM_DROP, RIM_WIDTH), &stone));
    holder
}
