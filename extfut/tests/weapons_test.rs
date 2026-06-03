//! Weapon tests.
//! 

use extfut::{dmg::*, ship::Ship, weapon::*};

#[test]
fn weapon_direct_dmg_model_vs_damageable() {
    let mut s = Ship::default();
    let w = extfut::weapon::Weapon::Direct { model: DamageModel::Kinetic { power: 2.0, delivery: DamageDelivery::Concussive, speed: DeliverySpeed::Mps { value: 900.0 } } };

    assert_eq!(s.hp().value(), s.hp().max());
    w.dmg(&mut s, true);
    assert_ne!(s.hp().value(), s.hp().max());
}

#[test]
fn weapon_energy_dmg_model_vs_damageable() {
    let mut s = Ship::default();
    let w = Weapon::Direct { model: DamageModel::Energy { power: 2.0, em: false, speed: DeliverySpeed::Relativistic } };

    assert_eq!(s.hp().value(), s.hp().max());
    w.dmg(&mut s, true);
    assert_ne!(s.hp().value(), s.hp().max());
}
