use reloj_legion::resumen;

#[test]
fn segundos_y_minutos() {
    assert_eq!(resumen(0), "Duración · 00:00");
    assert_eq!(resumen(65), "Duración · 01:05");
    assert_eq!(resumen(3599), "Duración · 59:59");
}

#[test]
fn horas_sin_reiniciar_el_contador() {
    assert_eq!(resumen(3600), "Duración · 01:00:00");
    assert_eq!(resumen(3661), "Duración · 01:01:01");
    assert_eq!(resumen(360000), "Duración · 100:00:00");
    assert_eq!(resumen(u64::MAX), "Duración · 5124095576030431:00:15");
}
