use sample::foo::eq;

#[test]
fn eq_works() {
    assert!(eq(1, 1));
    assert!(!eq(1, 2));
}
