mod reloj;

pub fn resumen(segundos: u64) -> String {
    format!("Duración · {}", reloj::duracion(segundos))
}
