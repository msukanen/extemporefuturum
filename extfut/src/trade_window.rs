//! The window for trading: on the left the trader's wares, and below them what
//! the player has sold to that trader; on the right the player's own.
//!
//! It keeps track of what is picked and held, and asks for what should change
//! hands. The rules of that are the [Trader]'s business.

use godot::builtin::Side;
use godot::classes::control::{GrowDirection, LayoutPreset, SizeFlags};
use godot::classes::{
    CanvasLayer, HBoxContainer, Label, PanelContainer, StyleBoxFlat, VBoxContainer,
};
use godot::global::{HorizontalAlignment, Key};
use godot::prelude::*;

use crate::inventory::Stack;
use crate::item::{ItemKind, Material as Stuff};
use crate::player::Player;
use crate::trade::{Deal, NoDeal, Trader, price_asked, price_paid};
use crate::view::{kilograms, load};

/// Lines each side lists at once.
const ROWS: usize = 11;
const COLUMN_WIDTH: f32 = 430.0;
/// Seconds the mouse is held on an item before it changes hands, and from then
/// on between one and the next.
const HOLD_FIRST: f32 = 0.45;
const HOLD_REPEAT: f32 = 0.2;
/// Longest time counted at once, so that a hitch trades no flurry.
const HOLD_MOST: f32 = 0.1;

/// Whose side of the window. The trader's is on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Party {
    Trader = 0,
    Player = 1,
}

impl Party {
    const BOTH: [Self; 2] = [Self::Trader, Self::Player];
}

/// Where a listed stack is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shelf {
    /// The trader's own wares, to be bought.
    Stock,
    /// What the player has sold to them, to be bought back.
    Sold,
    /// The player's, to be sold.
    Pack,
}

/// A wish for items to change hands.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Order {
    pub from: Shelf,
    /// The stack they are in.
    pub index: usize,
    /// How many; as many as can be, if more than that.
    pub count: u32,
}

/// What came of a key.
pub(crate) enum Pressed {
    /// Not a key of this window's.
    Ignored,
    Taken,
    Order(Order),
}

/// A stack as listed on a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Listed {
    shelf: Shelf,
    index: usize,
    kind: &'static ItemKind,
    count: u32,
}

impl Listed {
    /// Whether this is the same stack of the same thing, however many are left.
    fn is(self, other: Self) -> bool {
        (self.shelf, self.index, self.kind) == (other.shelf, other.index, other.kind)
    }

    /// What one of them costs, or brings in.
    fn price(self) -> u32 {
        match self.shelf {
            Shelf::Stock => price_asked(self.kind),
            Shelf::Sold | Shelf::Pack => price_paid(self.kind),
        }
    }
}

/// One line of a side.
#[derive(Debug, Clone, Copy)]
enum Line {
    Item(Listed),
    /// Introduces what follows.
    Heading(&'static str),
    /// Stands for there being nothing.
    Empty(&'static str),
}

/// The mouse being held on an item.
#[derive(Debug, Clone, Copy)]
struct Hold {
    party: Party,
    /// The line it is on.
    line: usize,
    /// What was there when it began.
    item: Listed,
    all: bool,
    /// Seconds held, and the figure at which the next one goes.
    held: f32,
    due: f32,
    /// Seconds from the one before that to `due`.
    span: f32,
}

struct Row {
    frame: Gd<PanelContainer>,
    paint: Gd<StyleBoxFlat>,
    /// Name, number and price.
    cells: [Gd<Label>; 3],
}

struct Column {
    header: Gd<Label>,
    rows: Vec<Row>,
    footer: Gd<Label>,
    /// The line picked out on this side, which has an item if any line does.
    picked: usize,
    /// The line in the topmost row.
    first: usize,
    /// What there was when last shown.
    lines: Vec<Line>,
}

impl Column {
    fn item(&self, line: usize) -> Option<Listed> {
        match self.lines.get(line) {
            Some(&Line::Item(item)) => Some(item),
            _ => None,
        }
    }

    /// Picks the next item up or down, if there is one that way.
    fn step(&mut self, down: bool) {
        let item = |&line: &usize| self.item(line).is_some();
        let next = if down {
            (self.picked + 1..self.lines.len()).find(item)
        } else {
            (0..self.picked).rev().find(item)
        };
        self.picked = next.unwrap_or(self.picked);
    }

    /// Takes in new lines, keeping an item picked and in view.
    fn fill(&mut self, lines: Vec<Line>) {
        self.lines = lines;
        let last = self.lines.len().saturating_sub(1);
        self.picked = self.picked.min(last);
        // Where the picked one is gone, the one before it, or else after.
        if self.item(self.picked).is_none() {
            let item = |&line: &usize| self.item(line).is_some();
            let near = (0..self.picked)
                .rev()
                .find(item)
                .or_else(|| (self.picked + 1..=last).find(item));
            self.picked = near.unwrap_or(0);
        }
        // Scrolled no more than it takes to keep the picked one in view, so
        // that clicking never moves anything; all the way up for the first of
        // them, to show what comes before it.
        let first_item = (0..self.picked).all(|line| self.item(line).is_none());
        let top = if first_item { 0 } else { self.first.min(self.picked) };
        self.first = top
            .max((self.picked + 1).saturating_sub(ROWS))
            .min(self.lines.len().saturating_sub(ROWS));
    }
}

pub(crate) struct TradeWindow {
    layer: Gd<CanvasLayer>,
    frame: Gd<PanelContainer>,
    columns: [Column; 2],
    /// About the item picked out.
    about: Gd<Label>,
    /// What came of the last order.
    message: Gd<Label>,
    open: bool,
    /// The side the keys act on.
    focus: Party,
    hold: Option<Hold>,
}

impl TradeWindow {
    /// Builds the window, closed.
    pub fn new() -> Self {
        let mut style = StyleBoxFlat::new_gd();
        // Solid, for the help text lies behind it.
        style.set_bg_color(Color::from_rgb(0.03, 0.03, 0.05));
        style.set_content_margin_all(12.0);
        style.set_border_width_all(2);
        style.set_border_color(Color::from_rgb(0.45, 0.35, 0.65));
        let mut frame = PanelContainer::new_alloc();
        frame.add_theme_stylebox_override("panel", &style);
        frame.set_visible(false);

        let mut whole = VBoxContainer::new_alloc();
        // Close set, to stay clear of the status line below.
        whole.add_theme_constant_override("separation", 5);
        let mut title = text("Trade   (O / Esc: close)");
        title.add_theme_font_size_override("font_size", 20);
        whole.add_child(&title);
        let mut sides = HBoxContainer::new_alloc();
        sides.add_theme_constant_override("separation", 20);
        let columns = Party::BOTH.map(|_| {
            let mut holder = VBoxContainer::new_alloc();
            holder.add_theme_constant_override("separation", 1);
            holder.set_custom_minimum_size(Vector2::new(COLUMN_WIDTH, 0.0));
            let header = text("");
            holder.add_child(&header);
            let rows = (0..ROWS).map(|_| row()).collect::<Vec<_>>();
            for row in &rows {
                holder.add_child(&row.frame);
            }
            let footer = dim("");
            holder.add_child(&footer);
            sides.add_child(&holder);
            Column { header, rows, footer, picked: 0, first: 0, lines: Vec::new() }
        });
        whole.add_child(&sides);
        let about = text("");
        whole.add_child(&about);
        let mut message = text("");
        message.add_theme_color_override("font_color", Color::from_rgb(1.0, 0.85, 0.35));
        whole.add_child(&message);
        whole.add_child(&dim(
            "Up / Down: choose   Tab: other side   Right: buy or buy back   Left: sell\n\
             Shift: the whole stack   Or hold the mouse on an item to trade it",
        ));
        frame.add_child(&whole);

        let mut layer = CanvasLayer::new_alloc();
        // Over the help and the inventory.
        layer.set_layer(2);
        layer.add_child(&frame);
        // In the middle, growing evenly both ways.
        frame.set_anchors_and_offsets_preset(LayoutPreset::CENTER);
        frame.set_h_grow_direction(GrowDirection::BOTH);
        frame.set_v_grow_direction(GrowDirection::BOTH);

        Self {
            layer,
            frame,
            columns,
            about,
            message,
            open: false,
            focus: Party::Trader,
            hold: None,
        }
    }

    /// The node to be added to the scene.
    pub fn layer(&self) -> &Gd<CanvasLayer> {
        &self.layer
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens afresh, with the keys on the `focus` side.
    pub fn open(&mut self, focus: Party) {
        self.open = true;
        self.focus = focus;
        self.hold = None;
        for column in &mut self.columns {
            (column.picked, column.first) = (0, 0);
        }
        self.say("");
        self.frame.set_visible(true);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.hold = None;
        self.frame.set_visible(false);
    }

    /// Tells what came of an order.
    pub fn report(&mut self, from: Shelf, outcome: Result<Deal, NoDeal>) {
        let words = match outcome {
            Ok(Deal { kind, count, coins }) => {
                let verb = match from {
                    Shelf::Stock => "Bought",
                    Shelf::Sold => "Bought back",
                    Shelf::Pack => "Sold",
                };
                format!("{verb} {count} x {} for {}.", kind.name(), money(coins))
            }
            Err(refusal) => match refusal {
                NoDeal::Nothing => "Nothing to trade.",
                NoDeal::Dead => "The dead do no business.",
                NoDeal::TooFar => "Too far off.",
                NoDeal::Worthless => "Nobody wants that.",
                NoDeal::TraderShort => "The trader cannot pay for that.",
                NoDeal::TraderLoaded => "The trader has no room for that.",
                NoDeal::PlayerShort => "You cannot pay for that.",
                NoDeal::PlayerLoaded => "That is more than you can carry.",
            }
            .to_string(),
        };
        self.say(&words);
    }

    /// Brings what is shown up to date.
    pub fn show(&mut self, trader: &Trader, player: &Player) {
        let headers = [
            format!(
                "Trader   {}\nPack {} of {}",
                money(trader.coins()),
                kilograms(trader.grams()),
                kilograms(crate::trade::TRADER_CARRY)
            ),
            format!("You   {}\nCarrying {}", money(player.coins()), load(player)),
        ];
        let mut theirs = lines(Shelf::Stock, trader.stock().stacks(), "Nothing for sale.");
        if !trader.sold().is_empty() {
            theirs.push(Line::Heading("Sold by you, to be had back:"));
            theirs.extend(lines(Shelf::Sold, trader.sold().stacks(), ""));
        }
        let mine = lines(Shelf::Pack, player.inventory().stacks(), "Nothing at all.");

        let sides = Party::BOTH.into_iter().zip(headers).zip([theirs, mine]);
        for ((party, header), lines) in sides {
            let focused = party == self.focus;
            let held = self.hold.filter(|hold| hold.party == party);
            let column = &mut self.columns[party as usize];
            column.header.set_text(&header);
            column.fill(lines);
            for (at, row) in column.rows.iter_mut().enumerate() {
                let line = column.first + at;
                let (cells, ink) = match column.lines.get(line) {
                    Some(&Line::Item(item)) => {
                        let price = match item.price() {
                            0 => "-".to_string(),
                            price => money(price),
                        };
                        let name = item.kind.label();
                        ([name, format!("x {}", item.count), price], Color::WHITE)
                    }
                    Some(&Line::Heading(words)) => {
                        (only(words), Color::from_rgb(0.75, 0.62, 1.0))
                    }
                    Some(&Line::Empty(words)) => (only(words), Color::from_rgb(0.62, 0.62, 0.66)),
                    None => (only(""), Color::WHITE),
                };
                for (cell, words) in row.cells.iter_mut().zip(cells) {
                    cell.set_text(&words);
                    cell.set_modulate(ink);
                }
                let is_item = matches!(column.lines.get(line), Some(Line::Item(_)));
                let picked = is_item && line == column.picked;
                let color = match held.filter(|hold| picked && hold.line == line) {
                    // Filling up until it goes.
                    Some(hold) => {
                        let share = 1.0 - (hold.due - hold.held) / hold.span;
                        picked_color(true).lerp(
                            Color::from_rgb(0.75, 0.55, 0.1),
                            f64::from(share.clamp(0.0, 1.0)),
                        )
                    }
                    None if picked => picked_color(focused),
                    None => Color::from_rgba(0.0, 0.0, 0.0, 0.0),
                };
                row.paint.set_bg_color(color);
            }
            let items = |lines: &[Line]| {
                lines.iter().filter(|line| matches!(line, Line::Item(_))).count()
            };
            let above = items(&column.lines[..column.first]);
            let shown = (column.first + ROWS).min(column.lines.len());
            let below = items(&column.lines[shown..]);
            column.footer.set_text(&match (above, below) {
                (0, 0) => String::new(),
                (above, 0) => format!("... {above} more above"),
                (0, below) => format!("... {below} more below"),
                (above, below) => format!("... {above} more above, {below} below"),
            });
        }
        let column = &self.columns[self.focus as usize];
        self.about.set_text(&match column.item(column.picked) {
            Some(item) => about(item),
            None => "\n\n".to_string(),
        });
    }

    /// Acts on a key.
    pub fn key(&mut self, key: Key, shift: bool) -> Pressed {
        let focus = self.focus;
        let column = &mut self.columns[focus as usize];
        let count = if shift { u32::MAX } else { 1 };
        let order = column
            .item(column.picked)
            .map(|item| Order { from: item.shelf, index: item.index, count });
        match key {
            Key::UP => column.step(false),
            Key::DOWN => column.step(true),
            Key::TAB => {
                self.focus = match focus {
                    Party::Trader => Party::Player,
                    Party::Player => Party::Trader,
                }
            }
            // Towards the trader, and towards the player.
            Key::LEFT if focus == Party::Player => {
                return order.map_or(Pressed::Taken, Pressed::Order);
            }
            Key::RIGHT if focus == Party::Trader => {
                return order.map_or(Pressed::Taken, Pressed::Order);
            }
            Key::LEFT => self.say("Tab to your own side to sell."),
            Key::RIGHT => self.say("Tab to the trader's side to buy."),
            // Kept from doing anything drastic behind the window.
            Key::ENTER | Key::DELETE => {}
            _ => return Pressed::Ignored,
        }
        Pressed::Taken
    }

    /// Whether the window covers a point on the screen.
    pub fn covers(&self, at: Vector2) -> bool {
        self.open && self.frame.get_global_rect().contains_point(at)
    }

    /// The left button going down: picks the item under it and starts holding it.
    pub fn press(&mut self, at: Vector2, shift: bool) {
        self.hold = None;
        let Some((party, line, item)) = self.item_at(at) else {
            return;
        };
        self.focus = party;
        self.columns[party as usize].picked = line;
        self.hold = Some(Hold {
            party,
            line,
            item,
            all: shift,
            held: 0.0,
            due: HOLD_FIRST,
            span: HOLD_FIRST,
        });
    }

    /// Lets go of whatever is held.
    pub fn release(&mut self) {
        self.hold = None;
    }

    /// The pointer moving: leaving the held item lets go of it.
    pub fn motion(&mut self, at: Vector2) {
        if let Some(hold) = self.hold
            && !self
                .item_at(at)
                .is_some_and(|(party, line, _)| (party, line) == (hold.party, hold.line))
        {
            self.hold = None;
        }
    }

    /// The wheel turning over one side moves what is picked there.
    pub fn wheel(&mut self, at: Vector2, down: bool) {
        for party in Party::BOTH {
            let column = &mut self.columns[party as usize];
            let rect = column.header.get_global_rect();
            if (rect.position.x..rect.position.x + COLUMN_WIDTH).contains(&at.x) {
                self.focus = party;
                column.step(down);
                self.hold = None;
            }
        }
    }

    /// Lets time pass on a held item, asking for it to change hands when due.
    pub fn tick(&mut self, seconds: f32) -> Option<Order> {
        let hold = self.hold.as_mut()?;
        // The item that was there may have run out, bringing up another.
        let there = self.columns[hold.party as usize].item(hold.line);
        if !there.is_some_and(|there| there.is(hold.item)) {
            self.hold = None;
            return None;
        }
        hold.held += seconds.min(HOLD_MOST);
        if hold.held < hold.due {
            return None;
        }
        hold.due += HOLD_REPEAT;
        hold.span = HOLD_REPEAT;
        let count = if hold.all { u32::MAX } else { 1 };
        Some(Order { from: hold.item.shelf, index: hold.item.index, count })
    }

    fn say(&mut self, words: &str) {
        self.message.set_text(words);
    }

    /// The side, line and item shown at a point on the screen.
    fn item_at(&self, at: Vector2) -> Option<(Party, usize, Listed)> {
        if !self.open {
            return None;
        }
        Party::BOTH.into_iter().find_map(|party| {
            let column = &self.columns[party as usize];
            let row = column
                .rows
                .iter()
                .position(|row| row.frame.get_global_rect().contains_point(at))?;
            let line = column.first + row;
            Some((party, line, column.item(line)?))
        })
    }
}

/// The lines listing the stacks on one shelf, or saying there are none.
fn lines(shelf: Shelf, stacks: &[Stack], empty: &'static str) -> Vec<Line> {
    if stacks.is_empty() {
        return vec![Line::Empty(empty)];
    }
    let listed = |(index, stack): (usize, &Stack)| {
        Line::Item(Listed { shelf, index, kind: stack.kind(), count: stack.count() })
    };
    stacks.iter().enumerate().map(listed).collect()
}

/// The cells of a line with nothing but words on it.
fn only(words: &str) -> [String; 3] {
    [words.to_string(), String::new(), String::new()]
}

/// An amount of money in words.
pub(crate) fn money(coins: u32) -> String {
    if coins == 1 { "1 coin".to_string() } else { format!("{coins} coins") }
}

/// A few lines about a listed item.
fn about(item: Listed) -> String {
    let kind = item.kind;
    let use_of_it = if kind.heals() > 0 {
        format!("food, gives back {} hit points", kind.heals())
    } else if let Some(fitting) = kind.fitting() {
        format!("equipment, {}", fitting.describe())
    } else if kind.materials().is_empty() {
        "junk".to_string()
    } else {
        "goods".to_string()
    };
    let parts: Vec<String> = kind
        .materials()
        .iter()
        .map(|part| format!("{} g of {}", part.grams, material_name(part.material)))
        .collect();
    let made = if parts.is_empty() {
        "nothing of any use".to_string()
    } else {
        parts.join(", ")
    };
    let stacking = if kind.stacks() {
        format!("up to {} to a stack", kind.stack_limit())
    } else {
        "does not stack".to_string()
    };
    let prices = if kind.value() == 0 {
        "Of no interest to the trader.".to_string()
    } else if item.shelf == Shelf::Sold {
        format!("Yours for {} apiece, which is what you got for it.", money(item.price()))
    } else {
        format!(
            "The trader asks {} for one, and pays {}.",
            money(price_asked(kind)),
            money(price_paid(kind))
        )
    };
    format!(
        "{}: {use_of_it}\n{} each, {stacking}; made of {made}\n{prices}",
        kind.label(),
        kilograms(kind.grams())
    )
}

fn material_name(stuff: Stuff) -> &'static str {
    match stuff {
        Stuff::Iron => "iron",
        Stuff::Brass => "brass",
        Stuff::Wood => "wood",
        Stuff::Leather => "leather",
        Stuff::Meat => "meat",
        Stuff::Silver => "silver",
        Stuff::Gold => "gold",
        Stuff::Gem => "gemstone",
    }
}

fn picked_color(focused: bool) -> Color {
    if focused {
        Color::from_rgba(0.25, 0.35, 0.7, 1.0)
    } else {
        Color::from_rgba(0.3, 0.3, 0.34, 0.6)
    }
}

fn text(words: &str) -> Gd<Label> {
    let mut label = Label::new_alloc();
    label.set_text(words);
    label
}

/// Text of less importance.
fn dim(words: &str) -> Gd<Label> {
    let mut label = text(words);
    label.add_theme_color_override("font_color", Color::from_rgb(0.62, 0.62, 0.66));
    label
}

/// A line for one stack.
fn row() -> Row {
    let mut paint = StyleBoxFlat::new_gd();
    paint.set_bg_color(Color::from_rgba(0.0, 0.0, 0.0, 0.0));
    paint.set_content_margin(Side::LEFT, 6.0);
    paint.set_content_margin(Side::RIGHT, 6.0);
    let mut frame = PanelContainer::new_alloc();
    frame.add_theme_stylebox_override("panel", &paint);
    let mut line = HBoxContainer::new_alloc();
    let cells = [0.0, 60.0, 90.0].map(|width| {
        let mut cell = text("");
        if width == 0.0 {
            cell.set_h_size_flags(SizeFlags::EXPAND_FILL);
        } else {
            cell.set_custom_minimum_size(Vector2::new(width, 0.0));
            cell.set_horizontal_alignment(HorizontalAlignment::RIGHT);
        }
        line.add_child(&cell);
        cell
    });
    frame.add_child(&line);
    Row { frame, paint, cells }
}
