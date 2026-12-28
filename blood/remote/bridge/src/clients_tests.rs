use super::*;

#[test]
fn every_kind_of_client_builds() {
    for code in 0..7 {
        let kind = Kind::from_code(code).expect("kind");
        assert!(client(kind).is_some(), "{kind:?}");
    }
    assert_eq!(Kind::from_code(7), None);
}
