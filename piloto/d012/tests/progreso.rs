use progreso::etiqueta;

#[test]
fn total_desconocido() {
    assert_eq!(etiqueta(0, 0), "Sin total");
    assert_eq!(etiqueta(5, 0), "Sin total");
}

#[test]
fn redondeo_y_limites() {
    assert_eq!(etiqueta(0, 1), "Progreso · 0%");
    assert_eq!(etiqueta(1, 8), "Progreso · 13%");
    assert_eq!(etiqueta(2, 3), "Progreso · 67%");
    assert_eq!(etiqueta(1, 3), "Progreso · 33%");
    assert_eq!(etiqueta(9, 2), "Progreso · 100%");
}

#[test]
fn valores_grandes() {
    assert_eq!(etiqueta(u64::MAX, 1), "Progreso · 100%");
    assert_eq!(etiqueta(u64::MAX / 2, u64::MAX), "Progreso · 50%");
    assert_eq!(etiqueta(u64::MAX / 8, u64::MAX), "Progreso · 12%");
}
