//! [Ship]… or rather, a space ship more specifically.
//! 
//! *) English needs a much better word for spacecraft than "ship". Some other languages have their own for it, why not English?
use std::{collections::HashSet, fs};

use dicebag::DiceExt;
use lazy_static::lazy_static;
use serde::{Deserialize, Serialize};

// use crate::grade::Grade;

lazy_static! {
    /// Ship names to randomly select from.
    static ref SHIP_NAMES: HashSet<&'static str> = {
        let mut names = HashSet::new();
        const SN_FN: &'static str = concat!(env!("CARGO_MANIFEST_DIR"), "/data/ship-names.json");
        if let Ok(ship_names) = fs::read_to_string(SN_FN) {
            #[derive(Deserialize)]
            struct Names {
                names: Vec<String>,
            }
            let ns = serde_json::from_str::<Names>(&ship_names);
            if let Ok(names_struct) = ns {
                for name in names_struct.names {
                    let n: &'static str = Box::leak(name.into_boxed_str());
                    names.insert(n);
                }
            }
            names
        } else {
            log::warn!("No '{SN_FN}' found and thus resorting to default ship names…", );
            names.insert("Ant");
            names.insert("Bucket");
            names.insert("Clanker");
            names.insert("Dinger");
            names.insert("Elephant");
            // TODO ...etc.
            names
        }
    };
}

/// [Ships][Ship] in general.
#[derive(Debug, Deserialize, Serialize)]
pub struct Ship {
    /// [Ship]'s name.
    name: String,
    name_is_autogen: bool,
    /// [Ship]'s registry ID, e.g. "ABC-123".
    registry: String,
    // pub grade: Grade,
    pub size: ShipSize,
}

impl Default for Ship {
    fn default() -> Self {
        let name = gen_random_ship_name();
        let registry = gen_random_ship_registry(&name);
        Self {
            name,
            name_is_autogen: true,
            registry,
            // grade: Grade::default(),
            size: ShipSize::default(),
        }
    }
}

fn fmt3_(ch1:char, ch2: char, ch3: char) -> String {
    format!("{ch1}{ch2}{ch3}-{}{}{}", 1.d(9), 1.d(9), 1.d(9))
}

impl Ship {
    /// Get the [Ship]'s name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Set the [Ship]'s name.
    pub fn set_name(&mut self, ship_name: &str) {
        self.name = ship_name.into();
        self.new_registry();
    }

    /// Get the [Ship]'s registry ID.
    pub fn registry(&self) -> &str {
        &self.registry
    }

    /// Set [Ship]'s registry ID.
    fn new_registry(&mut self) {
        // Refuse to change ID if ship is renamed multiple times.
        if !self.name_is_autogen {
            return;
        }
        self.name_is_autogen = false;

        let xth_abc = || -> char {SHIP_REGISTRY_ABC.chars().nth((1.d(*SHIP_REGISTRY_ABC_LEN) - 1) as usize).unwrap()};
        let rnd2 = |ch1:char, ch2:char| -> String {fmt3_(ch1, ch2, xth_abc())};
        let rnd1 = |ch1:char| -> String {rnd2(ch1, xth_abc())};

        let words: Vec<&str> = self.name.split_whitespace().collect();
        self.registry = match words.len() {
            0 => fmt3_('U', 'N',  'K'),
            1 => rnd1(words[0].chars().nth(0).unwrap()),
            2 => rnd2(words[0].chars().nth(0).unwrap(), words[1].chars().nth(0).unwrap()),
            _ => fmt3_(
                words[0].chars().nth(0).unwrap(),
                words[1].chars().nth(0).unwrap(),
                words[2].chars().nth(0).unwrap())
        }
    }
}

/// Generate random name for e.g. a [Ship].
pub fn gen_random_ship_name() -> String {
    //TODO: name variety, lots of it!
    "UNNAMED <TODO>".to_string()
}

// const SHIP_REGISTRY_ABC: &'static str = "ABCDEFGHIJKLMNOPRSTUVWXYZ";
const SHIP_REGISTRY_ABC: &'static str = "ADEHIJKLMNOPRSTUVYÄÖ";
lazy_static! {
    static ref SHIP_REGISTRY_ABC_LEN: usize = SHIP_REGISTRY_ABC.len();
}

/// Generate some random-ish "ship registry ID".
/// 
/// # Return
/// A string in `ABC-123` format.
/// 
pub fn gen_random_ship_registry(ship_name: &str) -> String {
    // use ship name's first character as ID's first character.
    let ch1 = ship_name.chars().nth(0).unwrap();

    // randomize 2nd and 3rd character of the ID
    let index2 = (1.d(*SHIP_REGISTRY_ABC_LEN) - 1) as usize;
    let index3 = (1.d(*SHIP_REGISTRY_ABC_LEN) - 1) as usize;
    let ch2: char = SHIP_REGISTRY_ABC.chars().nth(index2).unwrap();
    let ch3 = SHIP_REGISTRY_ABC.chars().nth(index3).unwrap();

    fmt3_(ch1, ch2, ch3)
}

/// [Ship] size categories from the [smallest][ShipSize::Tiny] spaceworthy
/// to a humongous [megaship][ShipSize::Megaship].
/// 
/// Note: [Player][crate::player::Player] ship(s) are considered [smallish][ShipSize::SmallMedium] (with some late-game exception(s)?).
///
//TODO: some comparison "examples" for mental image…
#[derive(Debug, Deserialize, Serialize, PartialEq, PartialOrd, Eq, Ord)]
pub enum ShipSize {
    Tiny,
    Small,
    SmallMedium,
    Medium,
    LargeMedium,
    Large,
    VeryLarge,
    Huge,
    Gigantic,
    Megaship,
}

impl Default for ShipSize {
    /// Return a [Player][crate::player::Player]-suitable default [ShipSize].
    fn default() -> Self {
        Self::SmallMedium
    }
}
