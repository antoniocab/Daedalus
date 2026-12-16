pub fn duracion(segundos: u64) -> String {
    let horas = segundos / 3600;
    let minutos = segundos % 3600 / 60;
    let resto = segundos % 60;
    if horas == 0 {
        format!("{:02}:{:02}", minutos, resto)
    } else {
        format!("{:02}:{:02}:{:02}", horas, minutos, resto)
    }
}
