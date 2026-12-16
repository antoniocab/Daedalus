use paginacion::resumen;

#[test]
fn capacidad_invalida() {
    assert_eq!(resumen(0, 0), "Capacidad inválida");
    assert_eq!(resumen(1, 0), "Capacidad inválida");
}

#[test]
fn paginas_parciales() {
    assert_eq!(resumen(0, 3), "0 páginas");
    assert_eq!(resumen(1, 3), "1 página");
    assert_eq!(resumen(3, 3), "1 página");
    assert_eq!(resumen(4, 3), "2 páginas");
    assert_eq!(resumen(6, 3), "2 páginas");
}

#[test]
fn limites() {
    assert_eq!(resumen(u64::MAX, 2), "9223372036854775808 páginas");
    assert_eq!(resumen(u64::MAX, u64::MAX), "1 página");
    assert_eq!(resumen(u64::MAX, 1), "18446744073709551615 páginas");
}
