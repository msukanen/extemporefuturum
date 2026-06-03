#[cfg(feature = "readout-test")]
#[test]
fn print_armor_and_hp_values() {
    use super::*;
    _ = env_logger::try_init();
    for sz in ShipSize::sizes() {
        log::debug!("sz = {sz:?}, am = {}, hp = {}", sz.armor_mod(), sz.default_hp());
    }
}
