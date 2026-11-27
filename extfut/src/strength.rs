//! How strength settles who gives way when bodies push against each other.

/// A side this many times as strong as the other cannot be budged by it at all.
pub const OVERPOWERING: u32 = 3;
/// Highest strength there is; the lowest is 1.
pub const MAX_STRENGTH: u32 = 100;

/// Brings a figure into the range of strengths there are.
pub fn clamped(strength: u32) -> u32 {
    strength.clamp(1, MAX_STRENGTH)
}

/// The share of a shove that one of strength `own` gives way to against one of
/// strength `other`: from 0, not budging, to 1, offering no resistance. The
/// shares of the two add up to 1, and equals give way by half each.
pub fn give_way(own: u32, other: u32) -> f32 {
    let (own, other) = (own.max(1), other.max(1));
    if own >= other.saturating_mul(OVERPOWERING) {
        return 0.0;
    }
    if other >= own.saturating_mul(OVERPOWERING) {
        return 1.0;
    }
    // In between, it goes by how many times as strong one is as the other.
    let edge = (other as f32 / own as f32).ln() / (OVERPOWERING as f32).ln();
    0.5 + 0.5 * edge
}
