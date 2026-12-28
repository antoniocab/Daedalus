# D-024 · Aceptación integral de Legion en macOS

El ensayo usa los binarios de producción de Daedalus, dos proyectos Rust generados en una carpeta temporal y tres ejecutables de prueba que imitan los protocolos de OpenCode, Codex y Claude Code. Ninguno necesita una cuenta. El entorno del host limita PATH al directorio temporal de los simuladores. Los permisos se entregan por tuberías. La compilación, Clippy, las pruebas de Rust, la generación de parches y SQLite son reales.

## D-024.6 · Aceptación local automatizada

Ejecuta la aceptación en un Mac con Apple Silicon. Revisa primero el historial con Gitleaks. Si faltan dependencias, `cargo fetch` necesita red para descargarlas. El script activa `CARGO_NET_OFFLINE=true` durante las comprobaciones. Los agentes simulados permiten validar el motor sin cuentas de proveedores.

Para reproducir el flujo desde la raíz de un clon limpio con Gitleaks, Rust 1.100.1, Clippy, rustfmt, Python 3, Node y las herramientas de Apple, usa los comandos siguientes. Los verificadores necesitan `/usr/bin/timeout`, `/usr/bin/sandbox-exec` y las herramientas accesibles en `/opt/homebrew/bin`, `/usr/local/bin`, `/usr/bin` o `/bin`.

```sh
git rev-parse HEAD
gitleaks git --redact --no-banner --log-opts=HEAD .
cargo fetch --locked --target aarch64-apple-darwin
bash piloto/d024/accept.sh
```

El [script](accept.sh) se detiene si falla cualquier etapa. Ejecuta formato, compilación del workspace, Clippy con avisos tratados como errores, todas las pruebas incluidas las ignoradas, compilación de distribución y los pilotos D-014, D-015, D-016 y D-024. Para repetir una etapa acepta `checks`, `tests`, `release` o el nombre del piloto, por ejemplo `bash piloto/d024/accept.sh D-015`. Compila primero los binarios que necesite esa etapa.

La comprobación habitual usa cinco rondas de D-024 con veinte mil hechos sintéticos. Para la aceptación prolongada ejecuta `LEGION_ROUNDS=50 bash piloto/d024/accept.sh`. Registra el SHA, las versiones de las herramientas, los resultados y las métricas de carga en [RESULTADOS.md](RESULTADOS.md). La distribución de escritorio y el acceso a proveedores reales tienen validaciones separadas.

## Candidato del motor · D-024.14

Para validar cambios locales antes de crear el commit, registra también la huella de las fuentes y los pilotos. Comprueba que se mantiene al acabar. El informe de resultados y el estado del plan se actualizan después del ensayo.

```sh
git diff --check
git diff HEAD | gitleaks stdin --redact --no-banner
git diff --binary HEAD -- Cargo.toml Cargo.lock crates tests piloto apps ':!piloto/d024/RESULTADOS.md' | shasum -a 256
LEGION_ROUNDS=50 bash piloto/d024/accept.sh
```

La última ronda cancela A mientras sus proveedores esperan. Antes de liberar la barrera se exige que ambos hayan terminado, que A conste como cancelado y que B siga en ejecución. La prueba usa proveedores simulados. Las pruebas de Ollama comprueban la solicitud de descarga en un servidor local simulado, sin medir la memoria física.

## Reproducción

Ejecutar desde la raíz en macOS con las herramientas de línea de comandos de Apple, Rust, Git, Python 3.9 o posterior y las dependencias de Cargo en caché. Los ensayos requieren procesos hijos, sockets Unix, PTY y las utilidades de macOS ps, lsof, nc y sandbox-exec.

```sh
export CARGO_NET_OFFLINE=true
cargo fmt --all --check
cargo build --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast -- --include-ignored --test-threads=1
cargo build --release --locked -p legion-host -p legion-cli
python3 piloto/d024/run.py --rounds 50
python3 piloto/d024/run.py --rounds 50 --facts 20000
python3 piloto/d024/run.py --rounds 2 --interactive
```

El modo interactivo muestra los dos parches de la primera ronda. Escribir `yes` autoriza aplicar A y rechazar B solo en los proyectos temporales. Cualquier otra respuesta interrumpe el ensayo antes de modificar las fuentes. El resto de rondas automatiza las decisiones para medir la repetibilidad. La carpeta se descarta al terminar.

Con `--facts 20000` el piloto prepara veinte mil hechos sintéticos para A en el catálogo temporal antes de iniciar el host. Consulta una clave diferente por IPC en cada ronda y comprueba su contenido. La ejecución predeterminada empieza con una base vacía. Para comparar, usa el mismo binario y ejecuta las series por separado. La segunda carga incluye consultas al grafo, por lo que la diferencia entre series puede tener varias causas.

## Qué debe cumplirse

1. Un único host mantiene dos proyectos con las mismas rutas relativas y la misma clave de idempotencia por ronda. Cada proyecto requiere un resultado distinto. El planificador divide el trabajo entre dos ejecutores. Una barrera comprueba que los cuatro procesos están vivos a la vez antes de dejarlos avanzar.
2. Los ejecutores solo reciben el archivo asignado. El revisor exige el diff y evidencia de pruebas. Reenviar la solicitud debe devolver el mismo objetivo sin repetir llamadas. La carpeta original permanece intacta hasta autorizar y aplicar por separado.
3. En cada ronda ordinaria se aplica A una sola vez y se rechaza B. El segundo intento de aplicación debe devolver `not_active`. En la última se cancela A con los ejecutores activos y se aplica B. Se verifican los archivos finales, el historial y los estados de SQLite.
4. Cada ronda debe volver a un único proceso. Se comprueba la salida de los ejecutores conocidos y, al cerrar el host, de todos los PID observados. Se revisan la integridad y las claves externas de SQLite, la ausencia de permisos en el volcado y el registro de errores del host.

## Recuperación en pruebas separadas

La batería del workspace incluye estas interrupciones en perfiles temporales distintos del ensayo de carga. La separación permite comprobar los efectos de una caída sin confundirlos con las métricas de un host continuo.

| Prueba | Criterio |
| --- | --- |
| `quota_restart_once` | Tras un 429 y un reinicio, conservar la pausa mientras la cuota siga bloqueada. Reanudar una sola vez al recuperarla. |
| `quota_reconcile_after_crash` | Marcar la reserva incierta y exigir reconciliación sin repetir la llamada interrumpida. |
| `crash_stops_worker_and_does_not_repeat` | Detener el trabajador y evitar el reenvío tras una caída. |
| `slash_goal_recovers_local_check_without_replaying_children` | Recuperar una verificación local sin volver a delegar. |
| `slash_goal_crash_never_replays_repair` | No volver a facturar una reparación de resultado desconocido. |

## Alcance de las mediciones

El muestreo de ps suma la memoria residente, el porcentaje de CPU indicado por macOS y los procesos del árbol del host. El tiempo acumulado de CPU corresponde al host. lsof cuenta descriptores numéricos y detecta sockets IPv4 o IPv6. Los picos muestreados pueden omitir procesos cortos y la suma de memoria puede contar páginas compartidas varias veces. Las CLI de control y el propio observador quedan fuera del árbol. Las lecturas de reposo se toman tras 600 ms al final de cada ronda. Al terminar se repiten cien consultas de historial sin crear objetivos y se compara el tamaño de la base.

El bloqueo de IP se calibra con nc en loopback y se aplica a los adaptadores simulados. La verificación de Rust conserva su propio sandbox sin acceso a red. macOS rechazó anidar ese sandbox en otro aplicado al host. En el recorrido completo, el control del host se limita a muestras de sockets. El contrato separado [D-021.6](../ACEPTACION.md) ejecuta el host con bloqueo de conexiones y un receptor local de control. Estos ensayos no permiten descartar conexiones muy breves entre muestras ni describir el tráfico de proveedores reales.

La revisión del código distingue las llamadas del [adaptador de API](../../crates/legion-runtime/src/api.rs), la [consulta de cuota de OpenCode Go](../../crates/legion-runtime/src/usage.rs) y las [publicaciones de Git](../../crates/legion-host/src/workspace/git/change.rs). Ninguna de esas operaciones se solicita durante el ensayo de carga. La [prueba con cuentas reales](RESULTADOS.md#trafico-real) se hizo aparte con autorización explícita. Los comandos de este documento solo ejecutan los simuladores. Repetir la prueba real consume cuota.

## Regresiones D-024.5

- `locks_are_bounded_and_recovery_respects_a_live_writer` comprueba el cierre de escritores tras retirar hilos, la exclusión durante un turno y la recuperación posterior. En Unix se elimina el nombre del archivo vacío mientras el escritor conserva el bloqueo. Se comprueba que la ruta todavía corresponde al mismo dispositivo e inodo. Al recuperar el catálogo se intenta limpiar los bloqueos residuales de proyectos conocidos.
- `quota_needs_a_status_or_provider_signal` distingue un estado HTTP 429 o un error estructurado de un identificador o recuento en texto. Los avisos de límite del proveedor siguen clasificándose por su diagnóstico y se conserva la espera de `Retry-After` expresada en segundos.
- `provider_group_is_reaped_on_timeout_and_overflow` usa una CLI local con un proceso hijo. `branches_auto_cancel_both_children` y `branches_timeout_stops_both_children` comprueban también los descendientes de dos ejecutores simultáneos. En Unix, cada invocación de inferencia utiliza un grupo privado. El host da al trabajador hasta 300 ms para cerrar esos grupos al perder el canal de control antes de forzar su terminación. Un proceso que abandone explícitamente el grupo queda fuera de esta garantía.
