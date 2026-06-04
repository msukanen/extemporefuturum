//! Sector — some designater sector in space.

use extfut_pm::Named;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, Named)]
pub struct Sector {
    name: String,
}
