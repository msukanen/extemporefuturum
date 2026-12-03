//! The on-screen controls for a touchscreen: drawn, and fed by the fingers.
//!
//! Where things go, and how the stick behaves, is in `touch_pad`. This keeps
//! track of which finger is where and what it is doing, and tells its owner
//! what to do about it; it never calls back into it.
//!
//! Godot makes a mouse of the first finger, so that a tap on the world is a
//! click without any help. The other fingers get no such treatment, which is
//! why the stick and the buttons go by the fingers themselves: one may hold the
//! stick, another the strike button, and a third dig. A finger on the stick or
//! a button has its mouse stood in for taken away, so as not to dig as well.

use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::{
    CanvasLayer, InputEvent, InputEventMagnifyGesture, InputEventMouseButton,
    InputEventMouseMotion, InputEventScreenDrag, InputEventScreenTouch, Label, Panel,
    StyleBoxFlat,
};
use godot::global::{HorizontalAlignment, MouseButton, VerticalAlignment};
use godot::prelude::*;

use crate::touch_pad::{Insets, Layout, Mode, Pad, Point, Stick, layout};

/// The finger that stands for a real mouse, being no touch.
const MOUSE: i64 = -100;
/// What Godot gives as the device of a mouse event it made from a touch.
const EMULATED: i32 = -1;

/// What a touch event comes to.
pub(crate) enum Outcome {
    /// Nothing for the controls; the event is the game's to deal with.
    Ignored,
    /// Used by the controls.
    Taken,
    /// A finger other than the first came down on the world, at a point.
    WorldPress(Vector2),
    /// That finger moved.
    WorldDrag(Vector2),
    /// That finger lifted.
    WorldRelease,
    /// Two fingers moved apart, by a factor (less than 1 is together).
    Zoom(f32),
}

/// What shows one button.
struct PadNode {
    pad: Pad,
    panel: Gd<Panel>,
    style: Gd<StyleBoxFlat>,
    label: Gd<Label>,
}

pub(crate) struct TouchControls {
    layer: Gd<CanvasLayer>,
    stick_base: Gd<Panel>,
    stick_base_style: Gd<StyleBoxFlat>,
    knob: Gd<Panel>,
    pads: Vec<PadNode>,
    stick: Stick,
    layout: Layout,
    /// What the layout was made for.
    made_for: Option<(Point, Insets, Mode)>,
    /// The fingers on buttons, and which.
    held: Vec<(i64, Pad)>,
    /// The fingers that came down on the world and are still there.
    loose: Vec<i64>,
    /// The finger digging, if it is not the first, which has a mouse of its own.
    world: Option<i64>,
    commands: Vec<Pad>,
    enabled: bool,
}

fn panel_style(color: Color, border: Color) -> Gd<StyleBoxFlat> {
    let mut style = StyleBoxFlat::new_gd();
    style.set_bg_color(color);
    style.set_border_color(border);
    style.set_border_width_all(2);
    style
}

fn ink(pad: Pad, pressed: bool) -> Color {
    match (pad, pressed) {
        (Pad::Attack, false) => Color::from_rgba(0.5, 0.1, 0.1, 0.5),
        (Pad::Attack, true) => Color::from_rgba(0.9, 0.2, 0.15, 0.75),
        (_, false) => Color::from_rgba(0.07, 0.07, 0.12, 0.5),
        (_, true) => Color::from_rgba(0.45, 0.55, 0.9, 0.75),
    }
}

const EDGE: Color = Color::from_rgba(0.8, 0.8, 0.92, 0.55);

fn point(at: Vector2) -> Point {
    (at.x, at.y)
}

impl TouchControls {
    /// Makes the controls, for a touchscreen if `enabled`.
    pub fn new(enabled: bool) -> Self {
        let mut layer = CanvasLayer::new_alloc();
        // Over the HUD, but beneath windows, which are on layers of their own.
        layer.set_layer(2);
        layer.set_visible(enabled);

        let stick_base_style = panel_style(Color::from_rgba(0.07, 0.07, 0.12, 0.3), EDGE);
        let mut stick_base = Panel::new_alloc();
        stick_base.add_theme_stylebox_override("panel", &stick_base_style);
        stick_base.set_mouse_filter(MouseFilter::IGNORE);
        layer.add_child(&stick_base);
        let mut knob = Panel::new_alloc();
        let knob_style = panel_style(Color::from_rgba(0.75, 0.8, 0.95, 0.55), EDGE);
        let mut round = knob_style.clone();
        round.set_corner_radius_all(100);
        knob.add_theme_stylebox_override("panel", &round);
        knob.set_mouse_filter(MouseFilter::IGNORE);
        layer.add_child(&knob);

        let mut pads = Vec::new();
        for pad in Pad::ALL {
            let style = panel_style(ink(pad, false), EDGE);
            let mut panel = Panel::new_alloc();
            panel.add_theme_stylebox_override("panel", &style);
            panel.set_mouse_filter(MouseFilter::IGNORE);
            let mut label = Label::new_alloc();
            label.set_text(pad.label());
            label.set_horizontal_alignment(HorizontalAlignment::CENTER);
            label.set_vertical_alignment(VerticalAlignment::CENTER);
            label.set_mouse_filter(MouseFilter::IGNORE);
            label.add_theme_constant_override("outline_size", 4);
            label.add_theme_color_override("font_outline_color", Color::BLACK);
            panel.add_child(&label);
            label.set_anchors_and_offsets_preset(LayoutPreset::FULL_RECT);
            panel.set_visible(false);
            layer.add_child(&panel);
            pads.push(PadNode { pad, panel, style, label });
        }

        let nothing = layout((1.0, 1.0), Insets::default(), Mode::Window);
        Self {
            layer,
            stick_base,
            stick_base_style,
            knob,
            pads,
            stick: Stick::new((0.0, 0.0), 1.0),
            layout: nothing,
            made_for: None,
            held: Vec::new(),
            loose: Vec::new(),
            world: None,
            commands: Vec::new(),
            enabled,
        }
    }

    /// What to add to the scene.
    pub fn layer(&self) -> &Gd<CanvasLayer> {
        &self.layer
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.layer.set_visible(enabled);
        if !enabled {
            self.held.clear();
            self.loose.clear();
            self.world = None;
            if let Some(finger) = self.stick.finger() {
                self.stick.release(finger);
            }
        }
    }

    /// Puts everything where it goes for a screen of `canvas`, with `insets` of
    /// it unusable, and shows what `mode` calls for.
    pub fn arrange(&mut self, canvas: Vector2, insets: Insets, mode: Mode) {
        let key = (point(canvas), insets, mode);
        if self.made_for != Some(key) {
            self.made_for = Some(key);
            self.layout = layout(key.0, insets, mode);
            self.place();
        }
        // Whatever has gone off the screen takes its finger with it.
        if self.layout.stick.is_none()
            && let Some(finger) = self.stick.finger()
        {
            self.stick.release(finger);
        }
        let shown = &self.layout.pads;
        self.held.retain(|(_, pad)| shown.iter().any(|(there, _)| there == pad));
        self.show();
    }

    /// Where to walk, a direction not longer than 1.
    pub fn walk(&self) -> Point {
        self.stick.walk()
    }

    /// Whether the strike button is held.
    pub fn attacking(&self) -> bool {
        self.held.iter().any(|(_, pad)| *pad == Pad::Attack)
    }

    /// Whether a finger is down on the world to dig with, as opposed to being
    /// on the stick or a button.
    pub fn digging_finger_down(&self, mouse_held: bool) -> bool {
        // The first finger's mouse is on the stick or a button, then.
        let first_is_busy = self.stick.finger() == Some(0) || self.held.iter().any(|(f, _)| *f == 0);
        self.world.is_some() || (mouse_held && !first_is_busy)
    }

    /// How many fingers are down on the world.
    pub fn fingers_on_world(&self) -> usize {
        self.loose.len()
    }

    /// Hands over the buttons pressed since last time, oldest first.
    pub fn take_commands(&mut self) -> Vec<Pad> {
        std::mem::take(&mut self.commands)
    }

    /// Takes in one event.
    pub fn event(&mut self, event: &Gd<InputEvent>) -> Outcome {
        if !self.enabled {
            return Outcome::Ignored;
        }
        let event = event.clone();
        let event = match event.try_cast::<InputEventScreenTouch>() {
            Ok(touch) => {
                let (finger, at) = (i64::from(touch.get_index()), touch.get_position());
                return if touch.is_pressed() { self.press(finger, at) } else { self.lift(finger) };
            }
            Err(other) => other,
        };
        let event = match event.try_cast::<InputEventScreenDrag>() {
            Ok(drag) => return self.moved(i64::from(drag.get_index()), drag.get_position()),
            Err(other) => other,
        };
        let event = match event.try_cast::<InputEventMagnifyGesture>() {
            Ok(gesture) => return Outcome::Zoom(gesture.get_factor()),
            Err(other) => other,
        };
        let event = match event.try_cast::<InputEventMouseButton>() {
            Ok(button) => {
                if button.get_button_index() != MouseButton::LEFT {
                    return Outcome::Ignored;
                }
                let at = button.get_position();
                if button.get_device() == EMULATED {
                    // The first finger's mouse, whose finger has been seen to.
                    return self.shield(at);
                }
                return if button.is_pressed() { self.press(MOUSE, at) } else { self.lift(MOUSE) };
            }
            Err(other) => other,
        };
        if let Ok(motion) = event.try_cast::<InputEventMouseMotion>() {
            let at = motion.get_position();
            if motion.get_device() == EMULATED {
                return self.shield(at);
            }
            return self.moved(MOUSE, at);
        }
        Outcome::Ignored
    }

    /// A mouse made from a finger is not for the world where there are controls.
    fn shield(&self, at: Vector2) -> Outcome {
        if self.layout.covers(point(at)) { Outcome::Taken } else { Outcome::Ignored }
    }

    fn press(&mut self, finger: i64, at: Vector2) -> Outcome {
        let here = point(at);
        if self.layout.stick.is_some() && self.stick.press(finger, here) {
            return Outcome::Taken;
        }
        if let Some(pad) = self.layout.pad_at(here) {
            self.held.push((finger, pad));
            if !pad.is_held() {
                self.commands.push(pad);
            }
            return Outcome::Taken;
        }
        if finger == MOUSE {
            return Outcome::Ignored;
        }
        self.loose.push(finger);
        // The first finger has a mouse for digging with. Another digs only
        // when it is alone on the world, and otherwise is half of a pinch.
        if finger != 0 && self.loose.len() == 1 {
            self.world = Some(finger);
            return Outcome::WorldPress(at);
        }
        Outcome::Ignored
    }

    fn lift(&mut self, finger: i64) -> Outcome {
        let mut used = self.stick.release(finger);
        let before = self.held.len();
        self.held.retain(|(f, _)| *f != finger);
        used |= self.held.len() != before;
        self.loose.retain(|f| *f != finger);
        if self.world == Some(finger) {
            self.world = None;
            return Outcome::WorldRelease;
        }
        if used { Outcome::Taken } else { Outcome::Ignored }
    }

    fn moved(&mut self, finger: i64, at: Vector2) -> Outcome {
        if self.stick.drag(finger, point(at)) || self.held.iter().any(|(f, _)| *f == finger) {
            return Outcome::Taken;
        }
        if self.world == Some(finger) {
            return Outcome::WorldDrag(at);
        }
        Outcome::Ignored
    }

    /// Puts the nodes where the layout says.
    fn place(&mut self) {
        let unit = self.layout.unit;
        for node in &mut self.pads {
            let Some((_, rect)) = self.layout.pads.iter().find(|(pad, _)| *pad == node.pad) else {
                continue;
            };
            node.panel.set_position(Vector2::new(rect.x, rect.y));
            node.panel.set_size(Vector2::new(rect.w, rect.h));
            node.style.set_corner_radius_all((unit * 0.22) as i32);
            node.label.add_theme_font_size_override("font_size", (unit * 0.34) as i32);
        }
        if let Some((centre, radius)) = self.layout.stick {
            self.stick_base.set_position(Vector2::new(centre.0 - radius, centre.1 - radius));
            self.stick_base.set_size(Vector2::new(radius * 2.0, radius * 2.0));
            self.stick_base_style.set_corner_radius_all(radius as i32 + 1);
            let knob = radius * 0.5;
            self.knob.set_size(Vector2::new(knob * 2.0, knob * 2.0));
        }
        self.stick.place(self.layout.stick.map_or((0.0, 0.0), |s| s.0), self.layout.stick.map_or(1.0, |s| s.1));
    }

    /// Shows what is to be shown, in the state it is in.
    fn show(&mut self) {
        let held = &self.held;
        for node in &mut self.pads {
            let on = self.layout.pads.iter().any(|(pad, _)| *pad == node.pad);
            node.panel.set_visible(on);
            if on {
                let pressed = held.iter().any(|(_, pad)| *pad == node.pad);
                node.style.set_bg_color(ink(node.pad, pressed));
            }
        }
        let stick_on = self.layout.stick.is_some();
        self.stick_base.set_visible(stick_on);
        self.knob.set_visible(stick_on);
        if let Some((centre, _)) = self.layout.stick {
            let (dx, dy) = self.stick.knob();
            let half = self.knob.get_size() / 2.0;
            self.knob.set_position(Vector2::new(centre.0 + dx, centre.1 + dy) - half);
        }
    }
}
