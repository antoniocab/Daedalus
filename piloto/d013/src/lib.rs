mod paginas;

pub fn resumen(total: u64, capacidad: u64) -> String {
    format!("{} páginas", paginas::contar(total, capacidad))
}
