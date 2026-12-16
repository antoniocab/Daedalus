# D-010 · Legion conserva los ajustes de ambos modelos

**Resultado del 16 de diciembre de 2026** · Parche verificado en dos copias, aplicado al proyecto principal y comprobado de nuevo en el ejecutable de producción. El parche se conserva como evidencia histórica.

## El fallo

En el perfil manual, guardar el esfuerzo de un rol borraba el del otro. Al cambiar únicamente el principal de high a medium, el ejecutor pasaba de low a null. Además, dos procesos podían partir del mismo estado y sobrescribir ajustes distintos.

| Comprobación | Original | Con el parche |
|---|---|---|
| Pruebas existentes | 25 de 25 | 25 de 25 |
| Nueva regresión de CLI | Falló. Recibió null en lugar de low | Pasó en ambos sentidos |
| Conjunto ampliado | Sin los módulos nuevos | 41 de 41 en ambas copias |
| Prueba externa de procesos | Se detuvo al reproducir el fallo | 40 de 40 pares conservaron los dos ajustes |

## Quién hizo qué

Legion clasificó el objetivo como complejo por la concurrencia. Eligió automáticamente high para Opus y medium para Sonnet con la política ya guardada en piloto. Son niveles solicitados. Los eventos de Claude Code confirmaron los modelos claude-opus-5-5 y claude-sonnet-5-5 y el vínculo entre la llamada Agent y la respuesta del ejecutor en las dos pasadas.

Se usó el comando chat de Legion con un adaptador temporal de prueba para Claude Code sin acceso a archivos ni comandos por parte de los modelos. El adaptador pasó la configuración de Legion, recogió los bloques de Rust y separó la revisión final. La inserción de bloques, la compilación, la ejecución de pruebas y la creación del parche fueron pasos locales del ensayo. La CLI de Legion aún no automatiza este ciclo completo.

1. **Módulos de Rust, 102,20 s.** Tras el bloqueo inicial del envío de código privado se usó una especificación genérica. Opus planificó y revisó. Sonnet implementó la actualización parcial de dos preferencias y la transacción SQLite, con pruebas.
2. **Integración, 70,84 s.** Con autorización expresa para enviar los fragmentos de Rust, Opus encargó a Sonnet la integración real entre el núcleo, la CLI y SQLite, además de la prueba de regresión. Opus aprobó el código tras una revisión estática. Los tiempos se refieren a las invocaciones de Claude Code.

La revisión detectó riesgos en el manejo de errores y en la prueba de concurrencia. Localmente se reforzaron la comprobación de filas escritas, el manejo de valores nulos y la apertura de conexiones antes de sincronizar los hilos. Se añadieron comprobaciones del fallo de commit, los valores exactos de las escalas y la actualización concurrente con dos instancias de Store. El archivo [revisiones.json](revisiones.json) conserva las observaciones originales previas a esos ajustes.

## Alcance del cambio

El [parche](D-010.patch) modifica nueve archivos de Rust. Tanto auto como manual leen, modifican y guardan dentro de una transacción SQLite IMMEDIATE. Omitir un nivel conserva el valor existente. La opción manual --profile sigue borrando ambos ajustes. Las operaciones de consulta no escriben la política. Se mantiene la API de sustitución completa para quien quiera reemplazar todos los valores. No cambia el esquema ni se añaden dependencias.

## Verificación local

Solo para una copia anterior a la integración, este comando verifica la compatibilidad del parche histórico.

```sh
git apply --check piloto/D-010/D-010.patch
```

En una copia de ensayo con el parche aplicado se ejecutaron las pruebas de Rust, formato, Clippy y [la prueba externa](acceptance.py) con Python 3, Node y Git disponibles.

```sh
cargo fmt --all --check
cargo test --locked --workspace -- --include-ignored
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked
python3 piloto/D-010/acceptance.py target/debug/legion
```

La prueba externa crea proyectos y bases temporales. Lanza 40 pares de procesos independientes, comprueba los ajustes, verifica el aislamiento del proyecto vecino y ejecuta la comprobación de integridad de SQLite. Es una prueba de concurrencia acotada en macOS Apple Silicon.
