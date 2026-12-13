use extfut::touch_pad::{Insets, Layout, Mode, Pad, Point, Rect, Stick, layout};

const SCREEN: Point = (2340.0, 1080.0);

fn inside(rect: &Rect, screen: Point, insets: Insets) -> bool {
    rect.x >= insets.left
        && rect.y >= insets.top
        && rect.x + rect.w <= screen.0 - insets.right
        && rect.y + rect.h <= screen.1 - insets.bottom
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn lay(mode: Mode, insets: Insets) -> Layout {
    layout(SCREEN, insets, mode)
}

#[test]
fn a_stick_stands_still_within_its_dead_zone() {
    let mut stick = Stick::new((200.0, 800.0), 100.0);
    assert!(stick.press(0, (200.0, 800.0)));
    assert_eq!(stick.walk(), (0.0, 0.0));
    stick.drag(0, (210.0, 800.0));
    assert_eq!(stick.walk(), (0.0, 0.0), "a tenth of the way is still nothing");
}

#[test]
fn a_stick_walks_faster_the_further_it_is_pulled_and_never_beyond_one() {
    let mut stick = Stick::new((200.0, 800.0), 100.0);
    stick.press(0, (200.0, 800.0));
    stick.drag(0, (250.0, 800.0));
    let half = stick.walk();
    stick.drag(0, (300.0, 800.0));
    let full = stick.walk();
    assert!(half.0 > 0.0 && half.0 < full.0);
    assert!((full.0 - 1.0).abs() < 1e-5 && full.1.abs() < 1e-5);
    // Pulled far past the edge, in a slanting direction, it is still 1 long.
    stick.drag(0, (900.0, 1500.0));
    let (x, y) = stick.walk();
    assert!((x.hypot(y) - 1.0).abs() < 1e-5);
    assert!(x > 0.0 && y > 0.0, "right and down on screen are both positive");
    let (knob_x, knob_y) = stick.knob();
    assert!((knob_x.hypot(knob_y) - 100.0).abs() < 1e-3, "the knob stays on the stick");
}

#[test]
fn a_stick_takes_one_finger_at_a_time_and_only_near_it() {
    let mut stick = Stick::new((200.0, 800.0), 100.0);
    assert!(!stick.press(3, (900.0, 100.0)), "too far away to take hold");
    assert!(stick.press(1, (230.0, 800.0)));
    assert!(!stick.press(2, (190.0, 800.0)), "already held");
    assert!(!stick.drag(2, (500.0, 800.0)), "not its finger");
    assert!(!stick.release(2));
    assert!(stick.is_held());
    assert!(stick.release(1));
    assert!(!stick.is_held());
    assert_eq!(stick.walk(), (0.0, 0.0), "letting go stands still");
    assert_eq!(stick.knob(), (0.0, 0.0));
}

#[test]
fn a_finger_landing_a_little_outside_the_stick_still_takes_hold() {
    let mut stick = Stick::new((200.0, 800.0), 100.0);
    assert!(stick.press(0, (200.0 + 100.0 * Stick::GRAB - 1.0, 800.0)));
}

#[test]
fn moving_the_stick_keeps_its_finger() {
    let mut stick = Stick::new((200.0, 800.0), 100.0);
    stick.press(0, (300.0, 800.0));
    stick.place((300.0, 700.0), 200.0);
    assert!(stick.is_held());
    assert!(stick.walk().0 > 0.0, "still pulled to the right of the new middle");
}

#[test]
fn playing_shows_the_stick_and_the_buttons_for_play() {
    let play = lay(Mode::Play, Insets::default());
    assert!(play.stick.is_some());
    let shown: Vec<Pad> = play.pads.iter().map(|&(pad, _)| pad).collect();
    for pad in [
        Pad::Attack,
        Pad::Pack,
        Pad::Trade,
        Pad::Follow,
        Pad::Fit,
        Pad::ZoomIn,
        Pad::ZoomOut,
        Pad::Help,
        Pad::Test,
    ] {
        assert!(shown.contains(&pad), "{pad:?} should be there");
    }
    for pad in [Pad::Close, Pad::Up, Pad::Down, Pad::Use, Pad::Drop] {
        assert!(!shown.contains(&pad), "{pad:?} should not be");
    }
}

#[test]
fn the_pack_adds_buttons_for_choosing_from_it() {
    let pack = lay(Mode::Pack, Insets::default());
    let shown: Vec<Pad> = pack.pads.iter().map(|&(pad, _)| pad).collect();
    for pad in [Pad::Up, Pad::Down, Pad::Use, Pad::Drop, Pad::Attack] {
        assert!(shown.contains(&pad), "{pad:?} should be there");
    }
}

#[test]
fn the_dead_get_only_a_way_to_start_over_clear_of_the_thumbs() {
    let dead = lay(Mode::Dead, Insets::default());
    assert!(dead.stick.is_none());
    assert_eq!(dead.pads.len(), 1);
    let (pad, again) = dead.pads[0];
    assert_eq!(pad, Pad::Again);
    let play = lay(Mode::Play, Insets::default());
    for (there, rect) in &play.pads {
        assert!(!overlap(&again, rect), "it is where {there:?} was");
    }
}

#[test]
fn a_window_shows_only_the_way_out() {
    let window = lay(Mode::Window, Insets::default());
    assert!(window.stick.is_none());
    assert_eq!(window.pads.len(), 1);
    assert_eq!(window.pads[0].0, Pad::Close);
}

#[test]
fn nothing_goes_into_the_edges_that_are_given_up() {
    // A camera at the left edge, as on the phone in landscape, and a gesture bar below.
    let insets = Insets { left: 140.0, top: 20.0, right: 60.0, bottom: 50.0 };
    for mode in [Mode::Play, Mode::Pack, Mode::Window, Mode::Dead] {
        let layout = lay(mode, insets);
        for (pad, rect) in &layout.pads {
            assert!(inside(rect, SCREEN, insets), "{pad:?} in {mode:?} is out of bounds: {rect:?}");
        }
        if let Some(((x, y), radius)) = layout.stick {
            let reach = radius * Stick::GRAB;
            assert!(x - radius >= insets.left && y + radius <= SCREEN.1 - insets.bottom);
            assert!(reach > radius);
        }
    }
}

#[test]
fn no_two_buttons_overlap_and_none_sits_on_the_stick() {
    for mode in [Mode::Play, Mode::Pack, Mode::Window] {
        let layout = lay(mode, Insets { left: 140.0, ..Insets::default() });
        for (i, (a, ra)) in layout.pads.iter().enumerate() {
            for (b, rb) in &layout.pads[i + 1..] {
                assert!(!overlap(ra, rb), "{a:?} and {b:?} overlap in {mode:?}");
            }
            if let Some((centre, radius)) = layout.stick {
                let (cx, cy) = ra.centre();
                let far = (cx - centre.0).hypot(cy - centre.1);
                assert!(far > radius * Stick::GRAB, "{a:?} is on the stick in {mode:?}");
            }
        }
    }
}

#[test]
fn buttons_are_found_where_they_are() {
    let layout = lay(Mode::Play, Insets::default());
    for (pad, rect) in &layout.pads {
        assert_eq!(layout.pad_at(rect.centre()), Some(*pad));
        assert!(layout.covers(rect.centre()));
    }
    assert_eq!(layout.pad_at((SCREEN.0 / 2.0, SCREEN.1 / 4.0)), None);
    assert!(!layout.covers((SCREEN.0 / 2.0, SCREEN.1 / 4.0)), "the middle of the world is free");
    let ((x, y), _) = layout.stick.unwrap();
    assert!(layout.covers((x, y)));
}

#[test]
fn the_safe_area_is_turned_into_insets_of_the_picture() {
    // A 2340x1080 screen with 130 pixels lost at the left to a camera,
    // drawn at half size.
    let safe = Rect::new(130.0, 0.0, 2210.0, 1080.0);
    let insets = Insets::from_safe_area(safe, (2340.0, 1080.0), (1170.0, 540.0));
    assert_eq!(insets, Insets { left: 65.0, top: 0.0, right: 0.0, bottom: 0.0 });
}

#[test]
fn a_safe_area_that_makes_no_sense_gives_no_insets() {
    // A desktop window smaller than, and not at the corner of, the screen.
    let safe = Rect::new(-50.0, -20.0, 2600.0, 1500.0);
    let insets = Insets::from_safe_area(safe, (1280.0, 720.0), (1280.0, 720.0));
    assert_eq!(insets.left, 0.0);
    assert_eq!(insets.top, 0.0);
    assert_eq!(insets.right, 0.0);
    assert_eq!(insets.bottom, 0.0);
    // And a huge loss is held to a share of the screen.
    let silly = Insets::from_safe_area(Rect::new(1000.0, 0.0, 100.0, 100.0), (1280.0, 720.0), (1280.0, 720.0));
    assert!(silly.left <= 1280.0 * 0.3 + 1e-3);
}

#[test]
fn every_button_has_a_label_and_only_the_strike_is_held() {
    for pad in Pad::ALL {
        assert!(!pad.label().is_empty());
        assert_eq!(pad.is_held(), pad == Pad::Attack);
    }
}
