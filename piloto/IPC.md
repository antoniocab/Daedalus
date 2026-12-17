# D-017 · Diagnóstico de Legion en macOS

La ventana AppKit y el comando `legion ipc` consultan la misma API local. Esta versión comprueba la conexión y el ciclo de vida mediante tareas de diagnóstico que verifican la integridad de su propio registro SQLite. Los comandos previos de Legion siguen usando el núcleo directamente. Este diagnóstico no ejecuta agentes ni aprueba cambios en repositorios.

## Repetir el ensayo

Desde la raíz del repositorio en macOS con Rust, las herramientas de Apple y Python 3 para el ensayo.

```sh
sh apps/macos/Diagnostic/build.sh
python3 piloto/aceptacion_d017.py
python3 piloto/aceptacion_d017.py --window
```

El primer ensayo comprueba la aplicación incluida en modo consola, sin buscar herramientas en el PATH. El segundo también abre la ventana, interrumpe el auxiliar temporal que inició la prueba y verifica que la ventana arranca un sustituto. Los perfiles son temporales. No se toca la base de proyectos, se solicitan credenciales ni se invocan modelos.

Para probarlo a mano, abre `target/DaedalusDiagnostic.app` y ejecuta `./target/release/legion ipc` en la terminal. El PID debe coincidir. Al cerrar la última conexión, el auxiliar termina cuando acaba el trabajo y transcurren dos segundos de inactividad. La ventana intenta una reconexión si se pierde el proceso. No hay un servicio instalado.

## Perfil y transporte

- `legion-host` se incluye en `Contents/Helpers/`. La CLI busca el auxiliar junto a su binario. Compila el workspace completo para disponer de ambos.
- El perfil predeterminado en macOS es `~/Library/Application Support/Daedalus/ipc`. Con `--profile` puedes indicar una ruta absoluta corta de uso exclusivo. El socket debe caber en el límite del sistema. En macOS la ruta completa de `host.sock` debe ocupar menos de 104 bytes.
- El directorio pertenece al usuario y se exige acceso privado (0700). El proceso bloquea el directorio, conserva un único propietario y crea `host.sock` con modo 0600. No se escucha en TCP. El permiso de acceso se basa en la cuenta local. Otros procesos de esa misma cuenta pueden consultar el canal. Los UUID identifican objetos y no autentican al cliente.
- El saludo no abre SQLite. La primera operación de diagnóstico abre `diagnostics.sqlite3` en el perfil. Tras una caída, pasa a interrumpidas las tareas sin finalizar cuando vuelve a abrir el registro. No se repiten ni se incluyen en las copias de proyectos de D-015. El registro persiste mientras se conserve el perfil de diagnóstico.

## Protocolo v1

[Tipos Rust](../crates/legion-protocol/src/lib.rs) · [Servidor](../crates/legion-host/src/server.rs) · [Prueba del contrato](aceptacion_d017.py)

Cada mensaje es un objeto JSON UTF-8 de hasta 16 KiB seguido de un salto de línea. La primera petición debe ser un saludo. La respuesta incluye la versión, el UUID de la petición y un resultado. Las peticiones que no se pueden interpretar reciben un error con identificador nulo. La conexión se cierra ante una versión incompatible o una petición sin negociar.

```json
{"version":1,"request":"00000000-0000-4000-8000-000000000001","command":{"op":"hello"}}
```

| Operación | Parámetros | Resultado |
|---|---|---|
| `hello` | Ninguno | `ready` con PID y capacidades disponibles |
| `start` | UUID de `project`, `thread` y `task` | `accepted` con indicador de duplicado. Reutilizar la tarea con otro hilo del mismo proyecto genera un conflicto. |
| `watch` | UUID de `project` y `task`, secuencia `after` | Flujo de eventos posteriores al cursor y `end` cuando termina la tarea. Usar cero para recuperar el historial. |
| `cancel` | UUID de `project` y `task` | Cancela solo una tarea de diagnóstico activa del proyecto indicado. |

Usa otra conexión para cancelar durante un flujo. La clave de deduplicación es el par proyecto y tarea. Al reconectar, conserva ese par y el último `seq` leído. Cada evento contiene el proyecto, el hilo, la tarea, el estado, la secuencia del registro y la hora Unix en milisegundos. La transición de estado y su evento se guardan en la misma operación SQLite.

## Alcance de la validación

Probado en macOS Apple Silicon. La firma ad hoc permite el ensayo local. Faltan la firma de distribución, la notarización, las pruebas de instalación, actualización y desinstalación en una cuenta limpia y la validación en Linux. Windows requiere implementar el transporte por tuberías con nombre. Antes de exponer operaciones privilegiadas se necesitará un control de sesión y permisos adicional.

## D-017.1 · Negociación y reanudación

El cliente nativo puede seguir enviando `hello` v1. La CLI nueva envía `negotiate` como primer mensaje. El host valida la versión antes de abrir SQLite y responde con `ready`, la lista compatible de operaciones y `granted`. Solo se concede la intersección entre lo ofrecido y lo solicitado. Una segunda negociación en la misma conexión se rechaza.

```json
{"version":1,"request":"00000000-0000-4000-8000-000000000002","command":{"op":"negotiate","requested":{"engine":["tasks"],"desktop":[],"permissions":{}}}}
```

El [contrato de capacidades](../crates/legion-protocol/src/capabilities.rs) separa las operaciones del motor de las del escritorio. Definir una capacidad no implica que exista el servicio. El [transporte](../crates/legion-host/src/transport.rs) se implementa en el host, fuera del protocolo. Solo se ha validado el socket Unix local de macOS.

- Las decisiones de aprobar, aplicar, confirmar y publicar se deniegan de forma predeterminada. El parámetro de laboratorio `--issue-approval` imprime una credencial efímera al iniciar el host. Se consume una vez como `proof` al negociar y solo habilita `approve` para reconocer diagnósticos completados en esa sesión. No registrar ni compartir esa salida. `apply` se rechaza incluso con ese permiso.
- En v1, `request` identifica cada petición, `project`, `thread` y `task` son UUID y el par proyecto y tarea evita ejecuciones duplicadas. `after` corresponde al último `seq` recibido. El evento lleva `time_ms` en milisegundos Unix.
- `ipc --check-stream` inicia una tarea de diagnóstico, lee el primer evento, reconecta y exige una secuencia creciente hasta el final. El host se cierra al quedar inactivo. Si queda otra ventana conectada, conserva su sesión.

Las pruebas que crean sockets y procesos reales requieren ejecución explícita fuera del verificador de código aislado.

```sh
cargo test --locked -p legion-host --test contracts -- --include-ignored
cargo test --locked -p legion-protocol
cargo build --workspace --locked --release
./target/release/legion ipc --check-stream
```

## D-017.2-B1 · Exclusión entre el host y la CLI

El host reserva en exclusiva la base de proyectos y el registro de diagnóstico antes de publicar el socket. En macOS, el perfil predeterminado reserva `~/Library/Application Support/Daedalus/legion.sqlite3`. Un perfil personalizado usa `<perfil>/legion.sqlite3` salvo que indiques `--db`. Para compartir un perfil con una base alternativa, pasa la misma ruta a `legion-host` y a `legion ipc`.

El archivo auxiliar `<base>-legion.lock` identifica la base por su ruta canónica. El sistema operativo libera el bloqueo al terminar el proceso, incluso tras una caída. El archivo vacío permanece en disco. No lo borres para desbloquear la base. El mecanismo requiere que todos los participantes lo respeten. Un binario antiguo o una herramienta SQLite externa puede ignorarlo.

Mientras el host mantenga la reserva, los comandos administrativos que necesiten abrir la base devuelven `profile_busy` antes de abrir o migrar SQLite. Cierra los clientes del perfil y espera la salida del auxiliar para usarlos en frío. Sin host, varios comandos de CLI pueden compartir la reserva y SQLite sigue coordinando sus transacciones. `doctor`, `backup inspect` y `backup keygen` siguen disponibles. La migración de operaciones en vivo al host queda para las siguientes entregas.

Tras compilar el workspace en modo release, ejecuta `python3 piloto/aceptacion_d0172b1.py` para comprobar los dos órdenes de arranque, la exclusión entre perfiles, las rutas alternativas, la recuperación tras una caída y el perfil predeterminado con un directorio personal temporal.
