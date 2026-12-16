mod paginas;

pub fn resumen(total: u64, capacidad: u64) -> String {
    if capacidad == 0 {
        return "Capacidad inválida".to_owned();
    }
    let paginas = paginas::contar(total, capacidad);
    if paginas == 1 {
        "1 página".to_owned()
    } else {
        format!("{paginas} páginas")
    }
}
