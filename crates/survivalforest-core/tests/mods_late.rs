//! Instalar mods cuando los objetos ya se usaron no hace nada (evita números cambiados).

#[test]
fn installing_after_use_is_refused() {
    let n = survivalforest_core::item::items().len();
    assert!(!survivalforest_core::modding::install(vec![]));
    assert_eq!(survivalforest_core::item::items().len(), n);
    assert!(survivalforest_core::modding::active_mods().is_empty());
}
