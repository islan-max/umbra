#[test]
fn version_file_matches_cargo() {
    assert_eq!(include_str!("../../../VERSION").trim(), env!("CARGO_PKG_VERSION"));
}
