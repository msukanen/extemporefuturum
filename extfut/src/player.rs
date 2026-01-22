use serde::{Deserialize, Serialize};

use crate::ship::Ship;

#[derive(Debug, Deserialize, Serialize)]
pub struct Player {
    pub name: String,
    pub ship: Ship,
}
