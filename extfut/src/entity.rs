use serde::{Deserialize, Serialize};

use crate::ship::Ship;

/// Some entity - maybe a player, enemy, or an angry badger.
#[derive(Debug, Deserialize, Serialize)]
pub struct Entity {
    pub name: String,
    pub ship: Ship,
}
