//! Locations, places, etc.

pub mod sector;

use sector::Sector;

pub trait Where {
    fn sector(&self) -> &Sector;
}
