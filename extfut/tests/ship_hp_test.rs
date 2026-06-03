use extfut::{dmg::Damageable, ship::{Ship, hp::HPState}, weapon::DamageModel};

#[test]
fn hp_set_max_clamps_current() {
    let mut s = Ship::default();
    let curr_hp = s.hp().clone();
    s.hp_mut().set_max(curr_hp.value() - 10.0).unwrap();
    assert!(s.hp() < curr_hp, "{} should be smaller than {}", s.hp(), curr_hp);
}

#[test]
fn hp_states() {
    let mut s = Ship::default();
    let max = s.hp().max();
    let dmg_model = DamageModel::HP { amount: 0.2 * max };

    assert!(matches!(s.hp().state(), (_,_,HPState::Stable)));
    s.dmg(dmg_model, true);
    assert!(matches!(s.hp().state(), (_,_,HPState::Stable)));

    let dmg_model = DamageModel::HP { amount: 0.01 * max };
    s.dmg(dmg_model, true);
    assert!(matches!(s.hp().state(), (_,_,HPState::Damaged)));
    
    s.hp_mut().set_value(f64::MAX).unwrap();
    
    let dmg_model = DamageModel::HP { amount: 0.799 * max };
    s.dmg(dmg_model, true);
    assert!(matches!(s.hp().state(), (_,_,HPState::Damaged)));

    let dmg_model = DamageModel::HP { amount: 0.001 * max };
    s.dmg(dmg_model, true);
    assert!(matches!(s.hp().state(), (_,_,HPState::Critical)));

    let dmg_model = DamageModel::HP { amount: max };
    s.dmg(dmg_model, true);
    assert!(matches!(s.hp().state(), (_,_,HPState::Wrecked)));
}
