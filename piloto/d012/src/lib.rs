mod calculo;

pub fn etiqueta(hechas: u64, total: u64) -> String {
    if total == 0 {
        return "Sin total".to_owned();
    }
    format!("Progreso · {}%", calculo::porcentaje(hechas, total))
}
