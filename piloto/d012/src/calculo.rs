pub fn porcentaje(hechas: u64, total: u64) -> u64 {
    let (hechas, total) = (u128::from(hechas), u128::from(total));
    ((hechas * 200 + total) / (total * 2)).min(100) as u64
}
