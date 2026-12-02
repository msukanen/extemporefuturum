//! The window of test options: buttons, number fields and switches for
//! everything the preview lets one change, in place of a key for each.
//!
//! The window only knows what it is asked to show. Whatever is clicked or typed
//! is put in a queue, which the owner takes from and applies at a time of its
//! own choosing; the window never calls back into it. Number fields hold to the
//! limits they are given, by what they accept and by what the buttons step to.

use std::cell::RefCell;
use std::rc::Rc;

use godot::classes::control::{FocusMode, GrowDirection, LayoutPreset, SizeFlags};
use godot::classes::{
    Button, CanvasLayer, CheckButton, Control, GridContainer, HBoxContainer, Label, LineEdit,
    PanelContainer, SpinBox, StyleBoxFlat, Theme, VBoxContainer,
};
use godot::global::HorizontalAlignment;
use godot::prelude::*;

/// Size of the lettering in the window.
const FONT_SIZE: i32 = 18;
/// Room left for a label, and for a number field, in pixels.
const LABEL_WIDTH: f32 = 190.0;
const FIELD_WIDTH: f32 = 96.0;
const STEP_BUTTON_WIDTH: f32 = 34.0;

/// What one entry in the window is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    /// A number between `min` and `max`, one `step` at a time for the buttons.
    Number { min: f64, max: f64, step: f64 },
    /// Something that is on or off.
    Switch,
    /// Something done at once, by a button.
    Action,
}

/// One entry in the window.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    /// What the entry belongs under. Entries of a kind of section stay together
    /// in the order given; actions have no section of their own.
    pub section: &'static str,
    pub label: &'static str,
    pub kind: Kind,
}

/// What was asked for: the entry's number in the list given, and the value, a
/// number or 0 or 1 for a switch. Nothing for an action.
pub(crate) type Request = (usize, f64);

type Queue = Rc<RefCell<Vec<Request>>>;

/// What shows an entry's value.
enum Widget {
    Number(Gd<SpinBox>),
    Switch(Gd<CheckButton>),
    Action,
}

pub(crate) struct TestWindow {
    layer: Gd<CanvasLayer>,
    panel: Gd<PanelContainer>,
    widgets: Vec<Widget>,
    /// The places typing goes, for knowing when it is going there.
    fields: Vec<Gd<LineEdit>>,
    queue: Queue,
}

impl TestWindow {
    /// Makes the window, shut, with a place for each of `entries`.
    pub fn new(entries: &[Entry]) -> Self {
        let queue = Queue::default();
        let mut widgets: Vec<Widget> = Vec::new();
        let mut fields = Vec::new();

        let mut style = StyleBoxFlat::new_gd();
        style.set_bg_color(Color::from_rgba(0.04, 0.04, 0.07, 0.98));
        style.set_content_margin_all(14.0);
        style.set_corner_radius_all(6);
        style.set_border_width_all(1);
        style.set_border_color(Color::from_rgb(0.35, 0.35, 0.45));
        let mut theme = Theme::new_gd();
        theme.set_default_font_size(FONT_SIZE);

        let mut panel = PanelContainer::new_alloc();
        panel.add_theme_stylebox_override("panel", &style);
        panel.set_theme(&theme);
        panel.set_visible(false);

        let mut page = VBoxContainer::new_alloc();
        page.add_theme_constant_override("separation", 10);
        panel.add_child(&page);

        // The title, and a way to close without the keyboard.
        let mut title_row = HBoxContainer::new_alloc();
        let mut title = Label::new_alloc();
        title.set_text("Test options");
        title.set_h_size_flags(SizeFlags::EXPAND_FILL);
        title.add_theme_color_override("font_color", Color::from_rgb(0.85, 0.72, 1.0));
        title_row.add_child(&title);
        let mut hint = Label::new_alloc();
        hint.set_text("F1 or Esc closes   ");
        hint.add_theme_color_override("font_color", Color::from_rgb(0.6, 0.6, 0.65));
        title_row.add_child(&hint);
        let mut close = Button::new_alloc();
        close.set_text("Close");
        close.set_focus_mode(FocusMode::NONE);
        let shut = panel.clone();
        close.connect(
            "pressed",
            &Callable::from_fn("close test options", move |_| {
                let mut panel = shut.clone();
                panel.set_visible(false);
                Variant::nil()
            }),
        );
        title_row.add_child(&close);
        page.add_child(&title_row);

        // Sections side by side, as columns, each entry in a row of its own.
        let mut columns = HBoxContainer::new_alloc();
        columns.add_theme_constant_override("separation", 28);
        let mut left = VBoxContainer::new_alloc();
        let mut right = VBoxContainer::new_alloc();
        for side in [&mut left, &mut right] {
            side.add_theme_constant_override("separation", 10);
            columns.add_child(&*side);
        }
        page.add_child(&columns);

        let mut sections: Vec<&'static str> = Vec::new();
        let mut grids: Vec<Gd<GridContainer>> = Vec::new();
        let mut actions = GridContainer::new_alloc();
        actions.set_columns(4);
        actions.add_theme_constant_override("h_separation", 8);
        actions.add_theme_constant_override("v_separation", 8);

        for (index, entry) in entries.iter().enumerate() {
            let widget = match entry.kind {
                Kind::Action => {
                    let mut button = Button::new_alloc();
                    button.set_text(entry.label);
                    button.set_focus_mode(FocusMode::NONE);
                    let queue = Rc::clone(&queue);
                    button.connect(
                        "pressed",
                        &Callable::from_fn("test action", move |_| {
                            queue.borrow_mut().push((index, 0.0));
                            Variant::nil()
                        }),
                    );
                    actions.add_child(&button);
                    Widget::Action
                }
                Kind::Number { .. } | Kind::Switch => {
                    let at = match sections.iter().position(|&s| s == entry.section) {
                        Some(at) => at,
                        None => {
                            sections.push(entry.section);
                            let mut block = VBoxContainer::new_alloc();
                            let mut heading = Label::new_alloc();
                            heading.set_text(entry.section);
                            heading.add_theme_color_override(
                                "font_color",
                                Color::from_rgb(0.7, 0.85, 1.0),
                            );
                            block.add_child(&heading);
                            let mut grid = GridContainer::new_alloc();
                            grid.set_columns(4);
                            grid.add_theme_constant_override("h_separation", 4);
                            grid.add_theme_constant_override("v_separation", 4);
                            block.add_child(&grid);
                            grids.push(grid);
                            let side = if (sections.len() - 1).is_multiple_of(2) { &mut left } else { &mut right };
                            side.add_child(&block);
                            sections.len() - 1
                        }
                    };
                    let grid = &mut grids[at];
                    let mut name = Label::new_alloc();
                    name.set_text(entry.label);
                    name.set_custom_minimum_size(Vector2::new(LABEL_WIDTH, 0.0));
                    grid.add_child(&name);
                    match entry.kind {
                        Kind::Number { min, max, step } => {
                            let mut field = SpinBox::new_alloc();
                            field.set_min(min);
                            field.set_max(max);
                            field.set_step(step);
                            field.set_horizontal_alignment(HorizontalAlignment::RIGHT);
                            field.set_select_all_on_focus(true);
                            field.set_custom_minimum_size(Vector2::new(FIELD_WIDTH, 0.0));
                            if let Some(line) = field.get_line_edit() {
                                fields.push(line);
                            }
                            let queue_typed = Rc::clone(&queue);
                            field.connect(
                                "value_changed",
                                &Callable::from_fn("test number", move |args| {
                                    let value = args.first().map_or(0.0, |v| v.to::<f64>());
                                    queue_typed.borrow_mut().push((index, value));
                                    Variant::nil()
                                }),
                            );
                            for (sign, symbol) in [(-1.0, "−"), (1.0, "+")] {
                                let mut button = Button::new_alloc();
                                button.set_text(symbol);
                                button.set_focus_mode(FocusMode::NONE);
                                button.set_custom_minimum_size(Vector2::new(STEP_BUTTON_WIDTH, 0.0));
                                let (stepped, queue) = (field.clone(), Rc::clone(&queue));
                                button.connect(
                                    "pressed",
                                    &Callable::from_fn("test step", move |_| {
                                        let value = (stepped.get_value() + sign * step).clamp(min, max);
                                        queue.borrow_mut().push((index, value));
                                        Variant::nil()
                                    }),
                                );
                                // Minus before the field, plus after it.
                                if sign < 0.0 {
                                    grid.add_child(&button);
                                    grid.add_child(&field);
                                } else {
                                    grid.add_child(&button);
                                }
                            }
                            Widget::Number(field)
                        }
                        _ => {
                            let mut check = CheckButton::new_alloc();
                            check.set_focus_mode(FocusMode::NONE);
                            let queue = Rc::clone(&queue);
                            check.connect(
                                "toggled",
                                &Callable::from_fn("test switch", move |args| {
                                    let on = args.first().is_some_and(|v| v.to::<bool>());
                                    queue.borrow_mut().push((index, f64::from(u8::from(on))));
                                    Variant::nil()
                                }),
                            );
                            grid.add_child(&check);
                            // The row is four cells wide.
                            for _ in 0..2 {
                                grid.add_child(&Control::new_alloc());
                            }
                            Widget::Switch(check)
                        }
                    }
                }
            };
            widgets.push(widget);
        }

        if actions.get_child_count() > 0 {
            let mut heading = Label::new_alloc();
            heading.set_text("Do now");
            heading.add_theme_color_override("font_color", Color::from_rgb(0.7, 0.85, 1.0));
            page.add_child(&heading);
            page.add_child(&actions);
        } else {
            actions.free();
        }

        let mut layer = CanvasLayer::new_alloc();
        layer.add_child(&panel);
        // Dead centre, growing outwards as it fills.
        panel.set_anchors_and_offsets_preset(LayoutPreset::CENTER);
        panel.set_h_grow_direction(GrowDirection::BOTH);
        panel.set_v_grow_direction(GrowDirection::BOTH);
        Self { layer, panel, widgets, fields, queue }
    }

    /// What to add to the scene.
    pub fn layer(&self) -> &Gd<CanvasLayer> {
        &self.layer
    }

    pub fn is_open(&self) -> bool {
        self.panel.is_visible()
    }

    pub fn set_open(&mut self, open: bool) {
        self.panel.set_visible(open);
    }

    /// Whether typing is going into one of the number fields, as opposed to
    /// being meant for the game.
    pub fn is_typing(&self) -> bool {
        self.is_open() && self.fields.iter().any(|field| field.has_focus())
    }

    /// Hands over what has been asked for since last time, oldest first.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut *self.queue.borrow_mut())
    }

    /// Shows the value of entry number `index`, without that counting as a
    /// request. Leaves alone what already shows it, so as not to disturb typing.
    pub fn show_value(&mut self, index: usize, value: f64) {
        match self.widgets.get_mut(index) {
            Some(Widget::Number(field)) => {
                if (field.get_value() - value).abs() > 1e-9 {
                    field.set_value_no_signal(value);
                }
            }
            Some(Widget::Switch(check)) => {
                let on = value != 0.0;
                if check.is_pressed() != on {
                    check.set_pressed_no_signal(on);
                }
            }
            _ => {}
        }
    }

    /// Takes the keyboard back from the number fields.
    pub fn stop_typing(&mut self) {
        for field in &mut self.fields {
            if field.has_focus() {
                field.release_focus();
            }
        }
    }
}
