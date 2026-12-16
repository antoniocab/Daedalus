pub fn contar(total: u64, capacidad: u64) -> u64 {
    if capacidad == 0 {
        return 0;
    }
    total.div_ceil(capacidad)
}
