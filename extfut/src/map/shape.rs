//! Basic location shapes.

use super::TilePos;
use crate::rng::Rng;

/// The outline of a location. `half_w` and `half_h` are the distances from the
/// centre tile to the edges of the bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Shape {
    Rect { half_w: i32, half_h: i32 },
    Ellipse { half_w: i32, half_h: i32 },
    /// Two bars crossing at the centre, each `2 * arm + 1` tiles thick.
    Cross { half_w: i32, half_h: i32, arm: i32 },
    /// Two bars meeting in a corner, each `2 * arm + 1` tiles thick.
    LShape { half_w: i32, half_h: i32, arm: i32, flip_x: bool, flip_y: bool },
}

impl Shape {
    pub fn random(rng: &mut Rng) -> Self {
        let half_w = rng.range(3, 6);
        let half_h = rng.range(3, 6);
        match rng.range(0, 3) {
            0 => Self::Rect { half_w, half_h },
            1 => Self::Ellipse { half_w, half_h },
            2 => Self::Cross { half_w, half_h, arm: rng.range(1, 2) },
            _ => Self::LShape {
                half_w,
                half_h,
                arm: rng.range(1, 2),
                flip_x: rng.chance(50),
                flip_y: rng.chance(50),
            },
        }
    }

    /// Half width and half height of the bounding box.
    pub const fn half_extent(&self) -> (i32, i32) {
        match *self {
            Self::Rect { half_w, half_h }
            | Self::Ellipse { half_w, half_h }
            | Self::Cross { half_w, half_h, .. }
            | Self::LShape { half_w, half_h, .. } => (half_w, half_h),
        }
    }

    /// Whether the tile at the given offset from the centre is floor.
    pub fn contains(&self, dx: i32, dy: i32) -> bool {
        let (half_w, half_h) = self.half_extent();
        if dx.abs() > half_w || dy.abs() > half_h {
            return false;
        }
        match *self {
            Self::Rect { .. } => true,
            Self::Ellipse { .. } => {
                // Ellipse reaching half a tile beyond the outermost centres,
                // in doubled coordinates to stay in integers.
                let (w, h) = (2 * half_w + 1, 2 * half_h + 1);
                (2 * dx * h).pow(2) + (2 * dy * w).pow(2) <= (w * h).pow(2)
            }
            Self::Cross { arm, .. } => dx.abs() <= arm || dy.abs() <= arm,
            Self::LShape { arm, flip_x, flip_y, .. } => {
                let x = if flip_x { -dx } else { dx };
                let y = if flip_y { -dy } else { dy };
                x <= -half_w + 2 * arm || y >= half_h - 2 * arm
            }
        }
    }

    /// Offset of a floor tile deep inside the shape, where corridors aim.
    pub const fn anchor(&self) -> TilePos {
        match *self {
            Self::LShape { half_w, half_h, arm, flip_x, flip_y } => {
                let x = arm - half_w;
                let y = half_h - arm;
                TilePos::new(if flip_x { -x } else { x }, if flip_y { -y } else { y })
            }
            _ => TilePos::new(0, 0),
        }
    }
}
