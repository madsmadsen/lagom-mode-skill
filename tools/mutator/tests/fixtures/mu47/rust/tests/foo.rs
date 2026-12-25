use sample::foo::lt;

#[test]
fn lt_works() {
    assert!(lt(1, 2));
    assert!(!lt(1, 1));
}
