use extfut::item::{ItemKind, Material, MaterialAmount, SPOON};

#[test]
fn spoon_is_made_of_iron() {
    assert_eq!(SPOON.name(), "spoon");
    assert_eq!(SPOON.value(), 1);
    assert_eq!(SPOON.materials(), [MaterialAmount::new(Material::Iron, 40)]);
}

#[test]
fn pure_junk_has_no_materials() {
    const GOO: ItemKind = ItemKind::new("goo", 0, &[]);
    assert!(GOO.materials().is_empty());
}

#[test]
fn item_can_have_several_materials() {
    const SWORD: ItemKind = ItemKind::new(
        "sword",
        25,
        &[
            MaterialAmount::new(Material::Iron, 900),
            MaterialAmount::new(Material::Leather, 80),
            MaterialAmount::new(Material::Brass, 60),
        ],
    );
    let grams: u32 = SWORD.materials().iter().map(|part| part.grams.get()).sum();
    assert_eq!(grams, 1040);
}

#[test]
#[should_panic(expected = "must not be zero")]
fn zero_amount_is_rejected_at_runtime() {
    let _ = MaterialAmount::new(Material::Wood, std::hint::black_box(0));
}
