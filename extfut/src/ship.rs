use serde::{Deserialize, Serialize};

use crate::grade::Grade;

#[derive(Debug, Deserialize, Serialize)]
pub struct Ship {
    pub name: String,
    pub grade: Grade,
}
