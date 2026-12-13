//! What the on-screen controls for a touchscreen are, and where they go: a
//! stick for walking, a button for striking, and buttons for the keys
//! otherwise pressed on a keyboard. Plain geometry, with no engine in it; the
//! drawing and the finger-watching are the view's own business (see `touch`).
//!
//! Everything is placed by the size of the screen and by how much of it is
//! unusable, such as where a camera sits in the edge, so that nothing is hidden
//! behind such a thing or put out of reach.

/// A place on the screen.
pub type Point = (f32, f32);

/// An area of the screen, as its top left corner and its size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, (x, y): Point) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn centre(&self) -> Point {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// How much of each edge of the screen is not to be used.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Insets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// The largest share of the screen, across or down, an edge may give up.
const MOST_INSET: f32 = 0.3;

impl Insets {
    /// What the screen's own report of its usable area comes to in the units
    /// the interface is drawn in. `safe` is in the pixels of the `window`, and
    /// the picture is `canvas` big, scaled to fit the window. Absurd reports,
    /// such as a usable area reaching beyond the window, give nothing.
    pub fn from_safe_area(safe: Rect, window: Point, canvas: Point) -> Self {
        let (scale_x, scale_y) = (canvas.0 / window.0.max(1.0), canvas.1 / window.1.max(1.0));
        let cap = |amount: f32, whole: f32| (amount.max(0.0)).min(whole * MOST_INSET);
        Self {
            left: cap(safe.x * scale_x, canvas.0),
            top: cap(safe.y * scale_y, canvas.1),
            right: cap((window.0 - (safe.x + safe.w)) * scale_x, canvas.0),
            bottom: cap((window.1 - (safe.y + safe.h)) * scale_y, canvas.1),
        }
    }
}

/// What is on show to touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Walking about.
    Play,
    /// With the inventory open, which gets buttons for choosing from it.
    Pack,
    /// Something that fills the middle of the screen, which only the way out of
    /// it is shown for.
    Window,
    /// Dead, which leaves only starting over.
    Dead,
}

/// One button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pad {
    /// Strikes for as long as it is held.
    Attack,
    Pack,
    Trade,
    Follow,
    Fit,
    ZoomIn,
    ZoomOut,
    Help,
    Test,
    Close,
    Up,
    Down,
    Use,
    Drop,
    Search,
    /// Starts over, once dead.
    Again,
}

impl Pad {
    pub const ALL: [Pad; 16] = [
        Pad::Search,
        Pad::Attack,
        Pad::Pack,
        Pad::Trade,
        Pad::Follow,
        Pad::Fit,
        Pad::ZoomIn,
        Pad::ZoomOut,
        Pad::Help,
        Pad::Test,
        Pad::Close,
        Pad::Up,
        Pad::Down,
        Pad::Use,
        Pad::Drop,
        Pad::Again,
    ];

    /// What the button says.
    pub const fn label(self) -> &'static str {
        match self {
            Pad::Attack => "\u{2694}",
            Pad::Pack => "Pack",
            Pad::Trade => "Trade",
            Pad::Follow => "Follow",
            Pad::Fit => "Fit",
            Pad::ZoomIn => "+",
            Pad::ZoomOut => "\u{2212}",
            Pad::Help => "Help",
            Pad::Test => "Test",
            Pad::Close => "Close",
            Pad::Up => "\u{25b2}",
            Pad::Down => "\u{25bc}",
            Pad::Use => "Use",
            Pad::Drop => "Drop",
            Pad::Search => "Search",
            Pad::Again => "Start over",
        }
    }

    /// Whether it is about being held down, rather than pressed.
    pub const fn is_held(self) -> bool {
        matches!(self, Pad::Attack)
    }
}

/// Where everything goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// A button's side, and the size the rest is a multiple of.
    pub unit: f32,
    /// The stick's middle and radius, if it is on show.
    pub stick: Option<(Point, f32)>,
    /// The buttons on show.
    pub pads: Vec<(Pad, Rect)>,
}

impl Layout {
    /// The button at a point, if any.
    pub fn pad_at(&self, at: Point) -> Option<Pad> {
        self.pads.iter().find(|(_, rect)| rect.contains(at)).map(|&(pad, _)| pad)
    }

    /// Whether a point is on any button, or at the stick.
    pub fn covers(&self, at: Point) -> bool {
        self.pad_at(at).is_some() || self.stick.is_some_and(|(centre, radius)| near(centre, at, radius * Stick::GRAB))
    }
}

/// Lays out the controls for a screen of `canvas`, keeping out of `insets`.
pub fn layout(canvas: Point, insets: Insets, mode: Mode) -> Layout {
    let (width, height) = canvas;
    let unit = height * 0.092;
    let gap = unit * 0.2;
    let edge = unit * 0.3;
    let left = insets.left + edge;
    let right = width - insets.right - edge;
    let bottom = height - insets.bottom - edge;
    let big = unit * 1.5;
    let mut pads = Vec::new();
    let mut stick = None;
    match mode {
        // Away from where the thumbs were, so that a blow still being struck
        // at the moment of death does not start over unasked.
        Mode::Dead => {
            let (w, h) = (unit * 3.6, unit * 1.4);
            let middle = (left + right) / 2.0;
            pads.push((Pad::Again, Rect::new(middle - w / 2.0, height * 0.62, w, h)));
        }
        Mode::Window => pads.push((Pad::Close, Rect::new(right - big, bottom - big, big, big))),
        Mode::Play | Mode::Pack => {
            let radius = height * 0.13;
            let centre = (left + radius * 1.1, bottom - radius * 1.1);
            stick = Some((centre, radius));
            pads.push((Pad::Attack, Rect::new(right - big, bottom - big, big, big)));
            // Above the strike button, the other thing done on the spot.
            let above = bottom - big - gap - unit;
            pads.push((Pad::Search, Rect::new(right - (big + unit) / 2.0, above, unit, unit)));
            // Two rows of four, to the left of the strike button; the lower
            // row first so it sits nearest the thumb.
            let grid_right = right - big - gap * 2.0;
            let rows: [[Pad; 4]; 2] = [
                [Pad::Pack, Pad::Trade, Pad::Follow, Pad::Fit],
                [Pad::ZoomIn, Pad::ZoomOut, Pad::Help, Pad::Test],
            ];
            let mut place = |row_from_bottom: usize, line: [Pad; 4]| {
                let y = bottom - unit - row_from_bottom as f32 * (unit + gap);
                for (column, pad) in line.into_iter().enumerate() {
                    let from_right = (3 - column) as f32;
                    let x = grid_right - unit - from_right * (unit + gap);
                    pads.push((pad, Rect::new(x, y, unit, unit)));
                }
            };
            place(0, rows[1]);
            place(1, rows[0]);
            if mode == Mode::Pack {
                place(2, [Pad::Up, Pad::Down, Pad::Use, Pad::Drop]);
            }
        }
    }
    Layout { unit, stick, pads }
}

fn near(a: Point, b: Point, distance: f32) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) <= distance
}

/// A stick for walking, held by one finger at a time.
#[derive(Debug, Clone, PartialEq)]
pub struct Stick {
    centre: Point,
    radius: f32,
    finger: Option<i64>,
    /// How far from the middle the finger is, as a share of the radius, not
    /// longer than 1.
    pull: Point,
}

impl Stick {
    /// How far out, in radiuses, a finger may land and still take hold.
    pub const GRAB: f32 = 1.4;
    /// The share of the radius, in the middle, that counts as standing still.
    pub const DEAD_ZONE: f32 = 0.15;

    pub fn new(centre: Point, radius: f32) -> Self {
        Self { centre, radius, finger: None, pull: (0.0, 0.0) }
    }

    /// Moves the stick, keeping hold of whatever finger has it.
    pub fn place(&mut self, centre: Point, radius: f32) {
        self.centre = centre;
        self.radius = radius;
        if let Some(finger) = self.finger {
            let at = (self.centre.0 + self.pull.0 * radius, self.centre.1 + self.pull.1 * radius);
            self.drag(finger, at);
        }
    }

    pub fn is_held(&self) -> bool {
        self.finger.is_some()
    }

    /// The finger holding the stick, if one is.
    pub fn finger(&self) -> Option<i64> {
        self.finger
    }

    /// A finger lands. True if the stick took it.
    pub fn press(&mut self, finger: i64, at: Point) -> bool {
        if self.finger.is_some() || !near(self.centre, at, self.radius * Self::GRAB) {
            return false;
        }
        self.finger = Some(finger);
        self.drag(finger, at);
        true
    }

    /// A finger moves. True if it was the stick's.
    pub fn drag(&mut self, finger: i64, at: Point) -> bool {
        if self.finger != Some(finger) {
            return false;
        }
        let (dx, dy) = ((at.0 - self.centre.0) / self.radius, (at.1 - self.centre.1) / self.radius);
        let length = dx.hypot(dy);
        self.pull = if length > 1.0 { (dx / length, dy / length) } else { (dx, dy) };
        true
    }

    /// A finger lifts. True if it was the stick's.
    pub fn release(&mut self, finger: i64) -> bool {
        if self.finger != Some(finger) {
            return false;
        }
        self.finger = None;
        self.pull = (0.0, 0.0);
        true
    }

    /// Where to walk: a direction no longer than 1, shorter the less the stick
    /// is pulled, and nothing at all within the dead zone. The first is
    /// towards the right of the screen, the second towards the bottom of it.
    pub fn walk(&self) -> Point {
        let length = self.pull.0.hypot(self.pull.1);
        if length <= Self::DEAD_ZONE {
            return (0.0, 0.0);
        }
        let speed = (length - Self::DEAD_ZONE) / (1.0 - Self::DEAD_ZONE);
        (self.pull.0 / length * speed, self.pull.1 / length * speed)
    }

    /// Where the knob is, as an offset from the middle of the stick.
    pub fn knob(&self) -> Point {
        (self.pull.0 * self.radius, self.pull.1 * self.radius)
    }
}
