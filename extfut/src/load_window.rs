//! The window shown at the start when there are runs to take up: one button
//! for each saved run, and one for starting afresh, which is also what closing
//! the window does.
//!
//! Like the test window, it only puts what was picked in a queue, for its owner
//! to take at a time of its own choosing.

use std::cell::RefCell;
use std::rc::Rc;

use godot::classes::control::{GrowDirection, LayoutPreset, SizeFlags};
use godot::classes::{
    Button, CanvasLayer, Label, PanelContainer, StyleBoxFlat, Theme, VBoxContainer,
};
use godot::prelude::*;

const FONT_SIZE: i32 = 20;
/// Room for the line telling a run from the others, in pixels.
const ROW_WIDTH: f32 = 520.0;
/// Kept over the rest of what is on screen.
const LAYER: i32 = 20;

/// What was picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    /// The run of this number in the list given.
    Load(usize),
    New,
}

/// A saved run, as it is offered.
pub(crate) struct Offer {
    pub title: String,
    /// What it is, or why it cannot be taken up.
    pub summary: String,
    pub readable: bool,
}

type Queue = Rc<RefCell<Vec<Choice>>>;

pub(crate) struct LoadWindow {
    layer: Gd<CanvasLayer>,
    panel: Gd<PanelContainer>,
    /// What gets the keyboard first.
    first: Option<Gd<Button>>,
    queue: Queue,
}

impl LoadWindow {
    /// Makes the window, shut, offering `offers`.
    pub fn new(offers: &[Offer]) -> Self {
        let queue = Queue::default();

        let mut style = StyleBoxFlat::new_gd();
        style.set_bg_color(Color::from_rgba(0.04, 0.04, 0.07, 0.98));
        style.set_content_margin_all(18.0);
        style.set_corner_radius_all(6);
        style.set_border_width_all(1);
        style.set_border_color(Color::from_rgb(0.35, 0.35, 0.45));
        let mut theme = Theme::new_gd();
        theme.set_default_font_size(FONT_SIZE);

        let mut panel = PanelContainer::new_alloc();
        panel.add_theme_stylebox_override("panel", &style);
        panel.set_theme(&theme);
        panel.set_visible(false);
        panel.set_anchors_and_offsets_preset(LayoutPreset::CENTER);
        panel.set_h_grow_direction(GrowDirection::BOTH);
        panel.set_v_grow_direction(GrowDirection::BOTH);

        let mut page = VBoxContainer::new_alloc();
        page.add_theme_constant_override("separation", 10);
        panel.add_child(&page);

        let mut title = Label::new_alloc();
        title.set_text("Take up a run where it was left?");
        title.add_theme_color_override("font_color", Color::from_rgb(0.85, 0.72, 1.0));
        page.add_child(&title);

        let mut first = None;
        for (index, offer) in offers.iter().enumerate() {
            let mut button = Button::new_alloc();
            button.set_text(&format!("{}:  {}", offer.title, offer.summary));
            button.set_text_alignment(godot::global::HorizontalAlignment::LEFT);
            button.set_custom_minimum_size(Vector2::new(ROW_WIDTH, 0.0));
            button.set_h_size_flags(SizeFlags::EXPAND_FILL);
            button.set_disabled(!offer.readable);
            let queue = Rc::clone(&queue);
            button.connect(
                "pressed",
                &Callable::from_fn("load run", move |_| {
                    queue.borrow_mut().push(Choice::Load(index));
                    Variant::nil()
                }),
            );
            page.add_child(&button);
            if offer.readable && first.is_none() {
                first = Some(button);
            }
        }

        let mut fresh = Button::new_alloc();
        fresh.set_text("Start a new run");
        let new_queue = Rc::clone(&queue);
        fresh.connect(
            "pressed",
            &Callable::from_fn("new run", move |_| {
                new_queue.borrow_mut().push(Choice::New);
                Variant::nil()
            }),
        );
        page.add_child(&fresh);
        let first = first.or(Some(fresh));

        let mut hint = Label::new_alloc();
        hint.set_text("Up / Down and Enter to choose; Esc starts a new run");
        hint.add_theme_color_override("font_color", Color::from_rgb(0.6, 0.6, 0.65));
        page.add_child(&hint);

        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(LAYER);
        layer.add_child(&panel);
        Self { layer, panel, first, queue }
    }

    pub fn layer(&self) -> &Gd<CanvasLayer> {
        &self.layer
    }

    /// Shows it, with the keyboard on the latest run. It must be in the tree.
    pub fn open(&mut self) {
        self.panel.set_visible(true);
        if let Some(button) = self.first.as_mut() {
            button.grab_focus();
        }
    }

    pub fn close(&mut self) {
        self.panel.set_visible(false);
    }

    /// What has been picked since last asked, oldest first.
    pub fn take_choices(&mut self) -> Vec<Choice> {
        std::mem::take(&mut *self.queue.borrow_mut())
    }
}
