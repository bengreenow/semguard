#[test]
fn it_works() {
    std::thread::sleep(std::time::Duration::from_millis(1));
    assert_eq!(shop::total(&shop::Receipt { total: shop::Cents(2) }).0, 2);
}
