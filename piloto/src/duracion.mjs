// D-001 · Caso de prueba para Legion. El defecto es intencionado.
export function duracion(segundos) {
  const minutos = Math.floor(segundos / 60)
  const resto = segundos % 60
  return String(minutos).padStart(2, '0') + ':' + String(resto)
}
