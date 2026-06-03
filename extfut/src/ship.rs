//! [Ship]… or rather, a space ship more specifically.
//! 
//! *) English needs a much better word for spacecraft than "ship". Some other languages have their own for it, why not English?
use std::{collections::HashSet, fs};

use dicebag::{DiceExt, RandomOf};
use extfut_pm::{PartialXperienced, Xperienced};
use lazy_static::lazy_static;
use serde::{Deserialize, Serialize};

use crate::{armor::Armor, designation::{Named, Registered}, dmg::{Damageable, Rebuildable}, error::StatError, rank::Rank, ship::{engine::Engine, hp::HP, size::ShipSize}, weapon::DamageModel, xp::XP};

pub mod drydock;
pub mod engine;
pub mod hp;
pub mod size;

lazy_static! {
    /// Ship names to randomly select from.
    /// 
    /// We try read in `/data/ship-names.json` and fall back to
    /// (super simple) hardcoded names if said file is not found.
    /// 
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
                    // blatant leak: the names are supposed to live thro whole runtime anyway.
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
#[derive(Debug, Clone, Deserialize, Serialize, Xperienced, PartialXperienced)]
pub struct Ship {
    /// [Ship]'s name.
    name: String,
    name_is_autogen: bool,
    /// [Ship]'s registry ID, e.g. "ABC-123".
    registry: String,
    /// [Size][ShipSize] of the [Ship].
    pub size: ShipSize,
    
    rank: Rank,
    xp: XP,
    next_xp: XP,

    hp: HP,
    /// Primary armoring of the ship. Subsystems may have their own in addition.
    armor: Armor,
    /// Ship's engine(s).
    engine: Vec<Engine>,
}

impl Default for Ship {
    fn default() -> Self {
        let name = gen_random_ship_name();
        let registry = gen_random_ship_registry(&name);
        let size = ShipSize::default();
        Self {
            name,
            name_is_autogen: true,
            registry,
            hp: size.default_hp(),
            armor: Armor::default(size),
            size,
            rank: 0,
            xp: 0,
            next_xp: 0,
            engine: vec![Engine::default_civilian(size)]
        }
    }
}

/// ABC-123 formatter with `123`-part randomized.
macro_rules! fmt_rnd3_ {
    ($ch1:expr, $ch2:expr, $ch3:expr) => {
        format!("{}{}{}-{}{}{}", $ch1, $ch2, $ch3, 1.d(9), 1.d(9), 1.d(9))
    };
}
/// Get random `SHIP_REGISTRY_ABC` index.
macro_rules! rnd_registry_abc_index {
    () => {(1.d(*SHIP_REGISTRY_ABC_LEN) - 1)};
}

impl Ship {
    /// Set [Ship]'s registry ID.
    /// 
    /// [Ship]'s registration can be changed only once, and it is done when
    /// assigning a proper (= non-default) name for the [Ship] with
    /// [Ship::set_name].
    fn new_registry(&mut self) {
        // Refuse to change ID if ship is renamed multiple times.
        if !self.name_is_autogen {
            return;
        }
        self.name_is_autogen = false;

        let xth_abc = || -> char { SHIP_REGISTRY_ABC.chars().nth(rnd_registry_abc_index!() as usize).unwrap() };
        let fmt2_ = |ch1:char, ch2:char| -> String { fmt_rnd3_!(ch1, ch2, xth_abc()) };
        let fmt1_ = |ch1:char| -> String { fmt2_(ch1, xth_abc()) };

        let words: Vec<&str> = self.name.split_whitespace().collect();
        self.registry = match words.len() {
            0 => fmt_rnd3_!('U', 'N',  'K'),
            1 => fmt1_(words[0].chars().nth(0).unwrap()),
            2 => fmt2_(words[0].chars().nth(0).unwrap(), words[1].chars().nth(0).unwrap()),
            _ => fmt_rnd3_!(
                words[0].chars().nth(0).unwrap(),
                words[1].chars().nth(0).unwrap(),
                words[2].chars().nth(0).unwrap())
        }
    }
}

/// Generate random name for e.g. a [Ship].
pub fn gen_random_ship_name() -> String {
    SHIP_NAMES.random_of().to_string()
}

// const SHIP_REGISTRY_ABC: &'static str = "ABCDEFGHIJKLMNOPRSTUVWXYZ";
const SHIP_REGISTRY_ABC: &'static str = "ADEHIJKLMNOPRSTUVY";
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
    let ch2: char = SHIP_REGISTRY_ABC.chars().nth(rnd_registry_abc_index!() as usize).unwrap();
    let ch3 = SHIP_REGISTRY_ABC.chars().nth(rnd_registry_abc_index!() as usize).unwrap();

    fmt_rnd3_!(ch1, ch2, ch3)
}

impl Damageable for Ship {
    fn dmg(&mut self, dmg_model: DamageModel, primary: bool) -> Option<f64> {
        let amount = match dmg_model {
            DamageModel::HP { amount } => amount,
            DamageModel::Kinetic { power, .. } => power,
            DamageModel::Energy { power, .. } => power,
        };
        
        // TODO see about secondary effects of the `dmg_model`.
        
        self.hp.dmg(DamageModel::HP { amount }, primary)
    }

    fn fix(&mut self, amount: f64) -> Result<(), StatError> {
        self.hp.fix(amount)
    }

    fn hp(&self) -> &HP {
        &self.hp
    }

    fn hp_mut(&mut self) -> &mut HP {
        &mut self.hp
    }
}

impl Rebuildable for Ship {
    fn rebuild(&mut self) -> Result<(f64, f64), StatError> {
        self.hp.set_value(f64::MAX)?;
        Ok((1.0, 1.0))
    }
}

impl Named for Ship {
    /// Get the [Ship]'s name.
    fn name<'a>(&'a self) -> &'a str {
        &self.name
    }

    /// Set the [Ship]'s name.
    /// 
    /// This also assigns new registration for the ship, if/when possible.
    fn set_name(&mut self, ship_name: &str) {
        self.name = ship_name.into();
        self.new_registry();
    }
}

impl Registered for Ship {
    /// Get the [Ship]'s registry ID.
    fn registry<'a>(&'a self) -> &'a str {
        &self.registry
    }

    /// Set the [Ship]'s registry ID.
    /// 
    /// Note that we *ignore* the given value here because [Ship] registry is
    /// directly related to its *original* name and is set exactly once during
    /// its lifetime.
    /// 
    /// See: [Ship::new_registry] and [Ship::set_name].
    fn set_registry(&mut self, _: &str) {
        self.new_registry();
    }
}
