pub fn total(items: &[u32]) -> u64 {
    items.iter().map(|&n| u64::from(n)).sum()
}

#[test]
fn suma_amplia() {
    assert_eq!(total(&[u32::MAX, 1]), 4294967296);
}
