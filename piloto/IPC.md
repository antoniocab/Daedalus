# D-017 · Diagnóstico de Legion en macOS

La ventana AppKit y el comando `legion ipc` consultan la misma API local. Esta versión comprueba la conexión y el ciclo de vida mediante tareas de diagnóstico que verifican la integridad de su propio registro SQLite. Este diagnóstico no ejecuta agentes ni aprueba cambios en repositorios.

## Repetir el ensayo

Desde la raíz del repositorio en macOS con Rust, las herramientas de Apple y Python 3 para el ensayo.

```sh
cargo build --locked --release -p legion-cli
sh apps/macos/Diagnostic/build.sh
python3 piloto/aceptacion_d017.py
python3 piloto/aceptacion_d017.py --window
```

El primer ensayo comprueba la aplicación incluida en modo consola, sin buscar herramientas en el PATH. El segundo también abre la ventana, interrumpe el auxiliar temporal que inició la prueba y verifica que la ventana arranca un sustituto. Los perfiles son temporales. El ensayo utiliza una base temporal, sin credenciales de proveedores ni llamadas a modelos.

Para probarlo a mano, abre `target/DaedalusDiagnostic.app` y ejecuta `./target/release/legion ipc` en la terminal. El PID debe coincidir. Al cerrar la última conexión, el auxiliar termina cuando acaba el trabajo y transcurren dos segundos de inactividad. La ventana comprueba la sesión y vuelve a conectar si se pierde el proceso. No hay un servicio instalado.

## Panel Proveedores

La ventana incorpora únicamente `legion-host` como auxiliar. El panel consulta su inventario con `providers --installed` y las versiones con `providers --versions`. El inventario es local al entorno de la app. Un host iniciado desde otra terminal puede tener un PATH distinto. El sondeo de arranque solo localiza archivos. La lectura explícita de versiones ejecuta binarios de confianza en carpetas temporales con un límite de cinco segundos por herramienta. El botón de novedades requiere confirmación, consulta npm por nombre de paquete y no envía rutas ni código. No comprueba actualizaciones de la aplicación contenedora. Antigravity queda sin comparación remota.

```sh
target/DaedalusDiagnostic.app/Contents/MacOS/DaedalusDiagnostic --probe-providers
target/DaedalusDiagnostic.app/Contents/MacOS/DaedalusDiagnostic --probe-providers --versions
```

En `cycle.run` los campos opcionales `reviewer`, `share_diff` y `record_versions` conservan la serialización anterior cuando se omiten. El relevo a `claude/sonnet` exige autorización explícita, equipo compatible y un intento. Consulta [el procedimiento](CICLO.md).

## Perfil y transporte

- `legion-host` se incluye en `Contents/Helpers/`. La CLI busca el auxiliar junto a su binario. Compila el workspace completo para disponer de ambos.
- El perfil predeterminado en macOS es `~/Library/Application Support/Daedalus/ipc`. Con `--profile` puedes indicar una ruta absoluta corta de uso exclusivo. El socket debe caber en el límite del sistema. En macOS la ruta completa de `host.sock` debe ocupar menos de 104 bytes.
- El directorio pertenece al usuario y se exige acceso privado (0700). El proceso bloquea el directorio, conserva un único propietario y crea `host.sock` con modo 0600. No se escucha en TCP. El permiso de acceso se basa en la cuenta local. Otros procesos de esa misma cuenta pueden consultar el canal. Los UUID identifican objetos y no autentican al cliente.
- El saludo no abre SQLite. La primera operación de diagnóstico abre `diagnostics.sqlite3` en el perfil. Tras una caída, pasa a interrumpidas las tareas sin finalizar cuando vuelve a abrir el registro. No se repiten ni se incluyen en las copias de proyectos de D-015. El registro persiste mientras se conserve el perfil de diagnóstico.

## Protocolo v1

[Tipos Rust](../crates/legion-protocol/src/lib.rs) · [Servidor](../crates/legion-host/src/server.rs) · [Prueba del contrato](aceptacion_d017.py)

Cada trama es un objeto JSON UTF-8 de hasta 16 KiB seguido de un salto de línea. La primera petición debe ser un saludo. La respuesta incluye la versión, el UUID de la petición y un resultado. Las peticiones que no se pueden interpretar reciben un error con identificador nulo. La conexión se cierra ante una versión incompatible o una petición sin negociar.

```json
{"version":1,"request":"00000000-0000-4000-8000-000000000001","command":{"op":"hello"}}
```

<a id="paginas-ipc"></a>
### D-024.19 · Páginas de transporte

El saludo sigue usando una sola trama de la versión 1. Si `ready` anuncia `pages: true`, el cliente puede incluir `pages: true` en la raíz de la petición de `files`, `usage` o `chat` con `send_provider`. Si falta el indicador en el saludo, el cliente omite el campo. Los permisos se negocian y comprueban igual que antes.

1. Serializa el objeto completo, incluidos versión, UUID, metadatos y escapes. Hasta 16.384 bytes de JSON UTF-8 se envía en una trama, más un salto de línea. El límite del mensaje paginado es de 1 MiB antes de dividirlo.
2. Cuando el mensaje supera una trama, cada línea contiene `version`, `request`, `offset`, `total` y `chunk`. El UUID identifica la misma petición en todas las páginas y en el objeto interior. `offset` y `total` cuentan bytes del JSON original. Cada `chunk` es un texto de hasta 8.000 bytes, cortado en un límite UTF-8. Salvo el último, contiene al menos 7.997 bytes. La trama con el texto escapado y sus metadatos también debe caber en 16 KiB.
3. Reúne las páginas consecutivas desde el byte cero, sin mezclar peticiones. Solo entrega el objeto tras validar la longitud total, la versión y el UUID. La respuesta se pagina de la misma forma, incluso cuando la petición cabe en una sola trama. En Rust usa `Request::encode` y `Response::decode` o el cliente `Live`.

Un exceso detectado al preparar la petición no escribe en el socket. Si la respuesta no cabe en el formato acordado, el host devuelve `invalid_request` con el mismo UUID. La sesión sigue disponible. Una secuencia incompleta, desordenada o con identificadores mezclados invalida el intercambio y requiere reconectar. Tras perder la respuesta de un guardado, vuelve a leer la revisión antes de decidir si lo repites.

### Operaciones

| Operación | Parámetros | Resultado |
|---|---|---|
| `hello` | Ninguno | `ready` con PID y capacidades disponibles |
| `start` | UUID de `project`, `thread` y `task` | `accepted` con indicador de duplicado. Reutilizar la tarea con otro hilo del mismo proyecto genera un conflicto. |
| `watch` | UUID de `project` y `task`, secuencia `after` | Flujo de eventos posteriores al cursor y `end` cuando termina la tarea. Usar cero para recuperar el historial. Un cursor futuro devuelve [`invalid_cursor`](#mantenimiento). |
| `cancel` | UUID de `project` y `task` | Cancela solo una tarea de diagnóstico activa del proyecto indicado. |

Usa otra conexión para cancelar durante un flujo. La clave de deduplicación es el par proyecto y tarea. Al reconectar, conserva ese par y el último `seq` leído. Cada evento contiene el proyecto, el hilo, la tarea, el estado, la secuencia del registro y la hora Unix en milisegundos. La transición de estado y su evento se guardan en la misma operación SQLite.

## Alcance de la validación

Probado en macOS Apple Silicon. La firma ad hoc permite el ensayo local. Faltan la firma de distribución, la notarización, las pruebas de instalación, actualización y desinstalación en una cuenta limpia y la validación en Linux. Windows requiere implementar el transporte por tuberías con nombre. Antes de exponer operaciones privilegiadas se necesitará un control de sesión y permisos adicional.

## D-017.1 · Negociación y reanudación

El cliente nativo puede seguir enviando `hello` v1. La CLI nueva envía `negotiate` como primer mensaje. El host valida la versión antes de abrir SQLite y responde con `ready`, la lista compatible de operaciones y `granted`. Solo se concede la intersección entre lo ofrecido y lo solicitado. Una segunda negociación en la misma conexión se rechaza.

```json
{"version":1,"request":"00000000-0000-4000-8000-000000000002","command":{"op":"negotiate","requested":{"engine":["tasks"],"desktop":[],"permissions":{}}}}
```

El [contrato de capacidades](../crates/legion-protocol/src/capabilities.rs) separa las operaciones del motor de las del escritorio. Definir una capacidad no implica que exista el servicio. El [transporte](../crates/legion-client/src/transport.rs) se comparte entre el host y los clientes, fuera del protocolo. Solo se ha validado el socket Unix local de macOS.

- Las decisiones de aprobar, aplicar, confirmar y publicar se deniegan de forma predeterminada. El parámetro de laboratorio `--issue-approval` imprime una credencial efímera al iniciar el host. Se consume una vez como `proof` al negociar y solo habilita `approve` para reconocer diagnósticos completados en esa sesión. No registrar ni compartir esa salida. `apply` se rechaza incluso con ese permiso.
- En v1, `request` identifica cada petición, `project`, `thread` y `task` son UUID y el par proyecto y tarea evita ejecuciones duplicadas. `after` corresponde al último `seq` recibido. El evento lleva `time_ms` en milisegundos Unix.
- `ipc --check-stream` inicia una tarea de diagnóstico, lee el primer evento, reconecta y exige una secuencia creciente hasta el final. El host se cierra al quedar inactivo. Si queda otra ventana conectada, conserva su sesión.

Las pruebas que crean sockets y procesos reales requieren ejecución explícita fuera del verificador de código aislado.

```sh
cargo build --workspace --locked
cargo test --locked -p legion-host --test contracts -- --include-ignored
cargo test --locked -p legion-protocol
cargo build --workspace --locked --release
./target/release/legion ipc --check-stream
```

## D-017.2-B1 · Exclusión entre el host y la CLI

El host reserva en exclusiva la base de proyectos y el registro de diagnóstico antes de publicar el socket. En macOS, el perfil predeterminado reserva `~/Library/Application Support/Daedalus/legion.sqlite3`. Un perfil personalizado usa `<perfil>/legion.sqlite3` salvo que indiques `--db`. Para compartir un perfil con una base alternativa, pasa la misma ruta a `legion-host` y a `legion ipc`.

El archivo auxiliar `<base>-legion.lock` identifica la base por su ruta canónica. El sistema operativo libera el bloqueo al terminar el proceso, incluso tras una caída. El archivo vacío permanece en disco. No lo borres para desbloquear la base. El mecanismo requiere que todos los participantes lo respeten. Un binario antiguo o una herramienta SQLite externa puede ignorarlo.

Mientras el host mantenga la reserva, los comandos administrativos que necesiten abrir la base devuelven `profile_busy` antes de abrir o migrar SQLite. Cierra los clientes del perfil y espera la salida del auxiliar para usarlos en frío. Sin host, varios comandos de CLI pueden compartir la reserva y SQLite sigue coordinando sus transacciones. `doctor`, `backup inspect` y `backup keygen` siguen disponibles. Los objetivos, la memoria, los ajustes y los ciclos autorizados pueden usar el host activo.

Tras compilar el workspace en modo release, ejecuta `python3 piloto/aceptacion_d0172b1.py` para comprobar los dos órdenes de arranque, la exclusión entre perfiles, las rutas alternativas, la recuperación tras una caída y el perfil predeterminado con un directorio personal temporal.

<a id="objetivos-recuperables"></a>
## D-024.17 · Recuperar objetivos desde un cliente sin caché

Negocia `workspace` y comprueba que el host anuncia `goal.view` y `goal.text`. La respuesta v1 de `goal_status` conserva `project`, `goal`, `state`, `last_seq`, `waiting` y `retry_at`. El objeto adicional `view` tiene la ficha del objetivo. Si el host es antiguo y falta la ficha, evita ofrecer acciones que dependan de ella.

1. Recorre `project_next` desde `after: null` y después `goal_next` desde `after: 0` en cada proyecto. Utiliza el último identificador de cada lista hasta recibir `end`. El orden entre proyectos depende del UUID.
2. Consulta `goal_status` con el UUID del proyecto y el número local del objetivo. La pareja `project` y `view.uuid` identifica el objetivo tras una restauración. `view.kind` distingue `manual`, `cycle`, `delegation` y `pilot`. `view.thread` es opcional.
3. Lee `view.objective`. Si `view.next` tiene valor, pide `goal_text` con `project`, `goal`, `uuid` y ese valor en `offset`. Concatena cada `chunk` y sigue su `next` hasta recibir `null`. Los desplazamientos están en bytes UTF-8. Cada fragmento contiene como máximo 2.048 bytes antes del escape JSON. En Rust, `Live::goal_status` reúne el texto y comprueba la identidad de cada respuesta.
4. Usa `goal_event` con `after: last_seq` para leer novedades. Para reconstruir el historial completo empieza en cero. Los números de secuencia pueden tener saltos. El estado, los contadores de progreso y el cursor se leen juntos. Vuelve a consultar la ficha tras una reconexión, si cambian los permisos o al recibir eventos.
5. Presenta las acciones que figuran en `view.actions`. El subconjunto `view.authorized` indica las autorizadas en esta sesión al consultar. Cruza las demás con `session_status.requestable` antes de pedir consentimiento. El host valida de nuevo estado, permisos, configuración, base y confirmaciones al ejecutar. Una reconexión nunca debe reenviar la operación perdida por iniciativa del cliente.

### Origen y progreso

Al crear un objetivo, envía el UUID local del hilo en `goal_create.thread`, `goal_add.thread` o `cycle.run` dentro de `job.thread`. El host comprueba el proyecto y guarda el vínculo en la transacción de alta. Una clave reutilizada con otro hilo devuelve `task_conflict`. Eliminar un hilo desvincula sus objetivos y conserva su historial. Los UUID de hilo quedan fuera de la entrada de los trabajadores.

`view.progress.events` cuenta los eventos guardados y `quota_calls` las llamadas contabilizadas por el gestor de cuotas. `completed` y `total` son recuentos de subtareas cuando el punto de control conserva el plan. Si faltan los datos se devuelven como `null`. La ficha omite claves de idempotencia, contexto de proveedores, parches y contenido de los puntos de control.

### Esperas y decisiones

| Fase de la ficha | Comportamiento del cliente |
|---|---|
| `queued`, `manual_pause` | Envía las acciones manuales por `goal_change`. |
| `running`, `planning`, `ready`, `executing`, `diagnosing`, `repairing`, `reviewing` | Consulta el progreso. Si `pause_requested` está activo, espera el siguiente punto de control. |
| `resume_plan`, `awaiting_coordinator` | El plan permite continuar cuando se cumplen sus requisitos. Una revisión suspendida requiere elegir coordinador. |
| `quota`, `quota_hold` | Solo muestra cuenta atrás si `scheduled` es verdadero. `retry_at` expresa segundos Unix de la próxima comprobación. Una retención manual requiere intervención. |
| `dispatch_uncertain`, `stalled` | El envío pudo realizarse o el objetivo dejó de avanzar. Nunca reenvíes automáticamente. |
| `approval`, `application`, `applying`, `reconcile` | Distingue revisar, aplicar una propuesta aprobada, esperar una escritura y reconciliarla. La confirmación de reconciliación requiere una vista previa reciente. |
| `applied`, `rejected`, `cancelled`, `failed`, `unavailable` | Sin acciones de ejecución ni cuenta atrás. |

Los identificadores `goal.pause`, `goal.resume` y `goal.cancel` indican variantes de `goal_change`. Los que empiezan por `cycle.` corresponden a operaciones de ciclo. `cycle.reconcile_confirm` representa `reconcile` con confirmación. Para probarlo sin proveedores reales, ejecuta `cargo test --locked -p legion-host --test contracts session:: -- --include-ignored --test-threads=1`.

## Ciclos de proyecto

Desde D-023.0, el host inicia una copia de su propio ejecutable como trabajador aislado de chat o ciclo. Los dos modos internos usan `legion-runtime`. La CLI de usuario es opcional. Para probar el aislamiento del chat basta con `cargo test --locked -p legion-host --test contracts standalone_chat_without_cli -- --ignored`. La prueba de ciclo usa la CLI como cliente externo y copia el host a una carpeta independiente.

Cada ciclo tiene una clave de idempotencia por proyecto. El host confirma el alta antes de lanzar el proceso de trabajo. Este recibe la configuración, el encargo y los recuerdos solicitados por una tubería privada. El host conserva la conexión a SQLite y registra el progreso aunque el cliente se desconecte.

### Permisos

La CLI lee el UUID de un solo uso en la primera línea de la entrada estándar. El límite de 64 bytes incluye el salto de línea. Admite LF o CRLF. Un permiso mal formado o demasiado largo se rechaza antes de contactar con el host. En `files save` el texto empieza inmediatamente después de esa línea y conserva sus espacios y saltos.

El cliente que inicia `legion-host` puede pedir varias credenciales con `--issue-cycle`. El host imprime un UUID por línea en el orden solicitado. El cliente debe capturar esa salida en privado, sin registrarla ni entregarla al modelo. Cada credencial se consume al negociar una sesión. El permiso dura lo que dure esa conexión. La CLI abre una conexión por comando. Un host iniciado con credenciales de ciclo espera hasta dos minutos de inactividad antes de salir.

| Credencial | Operación de la CLI con `--host-profile RUTA` |
|---|---|
| `run` | `cycle run` devuelve el identificador de inmediato. `cycle cancel ID` detiene el grupo del proceso de trabajo. |
| `approve` | `cycle authorize ID HUELLA` registra la decisión sin modificar archivos. `cycle reject ID` rechaza la propuesta. |
| `apply` | `cycle apply ID HUELLA` requiere la aprobación previa de esa propuesta. |
| `approve+apply` | `cycle approve ID HUELLA` combina ambas operaciones en una sesión. |

Para las operaciones de la tabla, pasa una credencial por la entrada estándar de la CLI desde una tubería privada. Si usas `--db`, selecciona el mismo archivo en el host y la CLI. El cliente de escritorio podrá conservar una sesión abierta. La credencial de diagnóstico `--issue-approval` no permite decidir sobre parches. Los permisos de ciclo no conceden permisos de commit ni de publicación.

`cycle show ID` permite leer la revisión y su huella sin credencial de escritura. La huella identifica el contenido, no concede permisos. En el protocolo, `cycle` con `operation.action=show` devuelve fragmentos del recibo. Para recuperar el historial usa `goal_event` con `after` igual al último `seq` recibido hasta obtener `end`.

### Recuperación y pruebas

Al reiniciar, el host conserva los planes recuperables en pausa y bloquea los envíos inciertos. Los ciclos interrumpidos sin punto seguro de continuación quedan fallidos. Si el mismo encargo vuelve con la misma clave, devuelve el objetivo existente. Si cambian el encargo o su configuración, devuelve `task_conflict`. Para ejecutar de nuevo hace falta una decisión explícita y una clave nueva.

La tabla local `cycle_intents` conserva la aprobación y, antes de escribir archivos, la huella esperada. Las exportaciones portables omiten esta tabla. Tras una caída, la primera apertura del catálogo por el host comprueba las aplicaciones pendientes sin repetir el parche.

<a id="recuperacion-independiente"></a>
### D-024.20 · Recuperación independiente y cierre de ciclos

**Recibo dañado.** Al abrir el catálogo, el host comprueba el recibo de cada aplicación pendiente y su correspondencia con la aprobación original. Si falta, es ilegible o ha cambiado, conserva el intento y registra `receipt_unavailable`. El estado sigue en `review`, con `view.phase=unavailable`, `waiting=uncertain` y sin acciones disponibles. Los reinicios sucesivos conservan el mismo cursor mientras no cambie la incidencia. Las demás aplicaciones del proyecto permanecen bloqueadas. Puedes seguir trabajando en los demás proyectos.

Conserva el catálogo y los archivos. Antes de restaurar una copia verificada, cierra el host y comprueba qué cambios posteriores contiene la carpeta. La reconciliación requiere el recibo original y la aprobación correspondiente. Una exportación portable omite los intentos de aplicación. Si falla el acceso a SQLite o el registro de la incidencia, el host comunica el error de almacenamiento.

**Cierre del proceso.** Tras recoger al trabajador, el host fija el tiempo consumido. En una transacción guarda el último cargo de cuota, el tiempo, las evidencias y el resultado del ciclo, o la espera por límite del proveedor. Si ya hubo cancelación, liquida el consumo y conserva el evento de cancelación. Ante un error de SQLite, reintenta la escritura hasta tres veces con esperas de 100, 250 y 500 ms. Durante esas esperas libera el bloqueo del catálogo y comprueba de nuevo que se trata de la misma ejecución antes de escribir.

Si se agotan los reintentos, intenta registrar el ciclo como fallido. Si tampoco puede guardar ese estado, el host avisa por la salida de errores. Recupera el acceso al catálogo y reinicia el host. Consulta el estado del objetivo y de la instancia antes de actuar. Una llamada incierta conserva su reserva y requiere [reconciliación de la instancia](CUOTAS.md). El reintento de almacenamiento nunca lanza un agente.

<a id="reconciliacion"></a>
### D-024.2 · Resolver un intento incierto

Cuando falla la aplicación o se recupera el catálogo, Legion compara la instantánea de fuentes y la revisión Git con las huellas guardadas. Si coinciden con el resultado esperado, registra `applied`. Si coinciden con la base original, retira la aprobación y vuelve a `review`. En ninguno de estos casos escribe el parche de nuevo.

Si el contenido es distinto o no se puede leer, las aplicaciones del proyecto quedan en espera. Busca el ciclo con `waiting=uncertain` o el evento `operation_uncertain`. Usa su ID, aunque hayas descubierto el bloqueo al intentar aplicar otra propuesta.

1. Revisa `legion cycle show ID` y los archivos reales, incluidos cambios pendientes o parciales.
2. Ejecuta `legion cycle reconcile ID`. Esta consulta muestra la decisión que corresponde al contenido observado y su huella de confirmación. Si falla la lectura, recupera el acceso a la carpeta y vuelve a inspeccionarla.
3. Si aceptas esa decisión, ejecuta `legion cycle reconcile ID --confirm HUELLA` en el mismo proyecto y perfil. Ante contenido distinto de ambas referencias, esto cierra la propuesta como `rejected` **y conserva todos los archivos tal como están**, incluidos posibles fragmentos del parche. Revisa la base antes de aprobar trabajo posterior.

En frío la CLI toma el bloqueo exclusivo del perfil. Con host usa `--host-profile RUTA` y entrega una credencial `apply` por la entrada estándar solo para confirmar. La sesión de escritorio necesita autorización Apply del proyecto. La consulta IPC usa `cycle` con `operation.action=reconcile` y `goal`. La respuesta `patch_recovery` contiene `outcome` y `confirmation`. Para confirmar envía el mismo comando con `confirm`. La huella no concede permiso.

La confirmación repite la inspección. Si cambia la instantánea o el intento, vuelve a revisar. Los archivos ajenos a la instantánea de Legion no intervienen en la huella. El bloqueo serializa las escrituras del host y no impide que un editor externo modifique el proyecto. Si pierdes la conexión, consulta el estado y el historial antes de actuar. No borres la base ni los bloqueos.

En macOS, estos ensayos usan proyectos temporales y agentes simulados. No necesitan credenciales de proveedores.

```sh
cargo build --workspace --locked
cargo test --locked -p legion-cli --test cycle hosted -- --ignored --test-threads=1
cargo test --locked -p legion --lib store::cycles
cargo test --locked -p legion-host --test contracts -- --include-ignored
```

<a id="chat-instancias"></a>
## D-024.21 · Borradores, respuestas e instancias

### Guardar desde varias ventanas

1. Lee `draft_revision` en `thread_info` o en `thread resume ID`. Conserva el UUID junto con el texto y las referencias a los adjuntos. El cursor de eventos `last_seq` es independiente.
2. Envía ese UUID en el campo `revision` de la operación `draft`. La respuesta `draft_saved` incluye el proyecto, el hilo y la nueva `revision`. La CLI acepta `thread draft ID TEXTO --revision UUID` y devuelve el nuevo UUID como cadena JSON.
3. Ante `draft_conflict`, conserva la edición local, vuelve a leer el hilo y permite comparar las dos versiones antes de decidir qué guardar. Un reintento automático con la revisión más reciente podría borrar la edición de otra ventana.

El UUID inicial es cero en un hilo nuevo o un borrador antiguo sin revisión. Una petición IPC que omite la revisión solo puede guardar en ese estado y recibe la respuesta anterior `saved`. Actualiza juntos el host y los clientes que escriban borradores. Cada guardado cambia el UUID, incluso si se repite el contenido. Cuando el texto y los adjuntos enviados coinciden con el borrador, Legion lo vacía y cambia la revisión en la misma transacción del mensaje. La exportación portable conserva el contenido y al importarlo se asigna una revisión nueva.

### M4.5.2 · Recuperar un turno largo

En `thread_info`, usa `active_request` para detener el turno en curso y lee desde `replay_after` hasta `last_seq` antes de seguir los eventos nuevos. El cursor parte de los últimos 500 eventos y retrocede hasta el inicio del turno si es necesario. El escritorio lee en lotes de 128. El historial para un proveedor se calcula aparte, con hasta 64 KiB de contenido reciente inspeccionado y 16 KiB de contexto serializado. Solo se comparten intercambios completos y se respetan los límites de limpieza y compactación.

La app adjunta `draft_revision` a `send_local` y `send_provider`, incluida la vista previa. Una revisión obsoleta devuelve `draft_conflict` antes de lanzar el proveedor. Al aceptar el envío, se vacía esa revisión si coincide el texto y se incluyen todos los adjuntos guardados, aunque se hayan añadido más en la revisión del contexto. Sin este campo opcional sigue exigiéndose coincidencia exacta para vaciar el borrador. El campo no forma parte del mensaje exportado.

### Interpretar el final de una respuesta

| Evento | Qué muestra el cliente |
|---|---|
| `completed` | Respuesta completa. Puede formar parte del historial autorizado para el siguiente turno. |
| `truncated` | Se alcanzó el límite de salida. Los fragmentos disponibles siguen visibles. |
| `failed` | Fallo con una causa acotada. Los registros antiguos pueden carecer de `cause`. |
| `cancelled` o `interrupted` | Cancelación o interrupción. El lector puede recuperar los fragmentos guardados. |

Solo `completed` incorpora el intercambio al contexto. OpenCode debe cerrar con `step_finish` y motivo `stop`. Codex debe confirmar el turno y Claude Code debe devolver un resultado válido. Un proceso que sale correctamente sin confirmar el final deja `failed` con `cause: incomplete`. Los demás valores de `cause` son `context`, `timeout`, `quota`, `invalid_response`, `tool_denied`, `provider` y `worker`. El cliente recibe la categoría sin el diagnóstico privado del proveedor. El evento de transporte `end` solo indica el fin de la lectura.

### Actualizar las instancias

Una configuración incompatible conserva su ID y alias. La fila incluye `issue` con el código de error y devuelve `target` y `availability` a `null`. Su estado es `incompatible`, salvo si debe seguir mostrando una reserva `reserved` o `uncertain`. Las demás filas siguen disponibles. Las configuraciones inválidas quedan fuera de la selección para ciclos con cuota y del informe de uso.

Si el alta, la baja o la conciliación se confirmó y después falló la actualización, el host devuelve `instances_committed` con `project` y `refresh_error`. La CLI avisa por stderr, imprime la confirmación en JSON y termina con éxito. Consulta de nuevo con `instances list`. Repetir la modificación podría actuar sobre un estado distinto. Si se pierde la conexión antes de recibir respuesta, consulta primero la lista para comprobar el resultado.

## Streaming de chat local

D-018.3 reutiliza `ChatWatch` en la conexión normal. Negocia `workspace` y `chat`, comprueba que el host anuncia `chat.watch` y abre el proyecto. El perfil de diagnóstico de lectura de un solo proyecto conserva sus restricciones.

1. Envía `chat_watch` con `project`, `thread` y `after`. Usa 0 al empezar o la última secuencia que hayas procesado en ese hilo. El cursor pertenece al par proyecto e hilo.
2. Las respuestas conservan el identificador de petición. Cada `chat_event` entrega el siguiente evento confirmado en SQLite. Valida el proyecto, el hilo y la secuencia antes de guardar el cursor. Un cursor futuro devuelve `invalid_cursor`.
3. Mientras el turno siga activo, el host espera sin retener el bloqueo de SQLite. Tras dos segundos sin cambios, `chat_pending` mantiene la conexión. Ese mensaje no avanza el cursor. `end` indica que el lector alcanzó el final y el hilo está inactivo.
4. Si el lector se desconecta, vuelve a negociar y ejecuta `chat_watch` desde el último evento procesado. Evita repetir `send`. Cancelar requiere `thread stop ID --key UUID` en otra conexión. Si cae el host, el siguiente arranque registra una sola interrupción al abrir el catálogo y conserva los fragmentos.

### Ensayo con Cabra

Compila con `cargo build --workspace --locked`. Para observar los fragmentos, inicia el host en un perfil temporal con `--cabra-delay-ms 250`. El valor normal es 0. La simulación admite de 0 a 500 ms y solo afecta a Cabra.

```sh
profile=$(mktemp -d /tmp/legion-stream.XXXXXXXX)
./target/debug/legion-host --profile "$profile" --cabra-delay-ms 250 &
```

El host termina al cabo de unos segundos sin clientes. Para reproducir la desconexión, la reconexión y la caída sin depender del tiempo que tardes en escribir comandos, ejecuta la prueba autónoma desde la raíz. Crea sus propios perfiles temporales.

```sh
cargo test --locked -p legion-host --test contracts streaming -- --ignored --test-threads=1
```

## Turnos con proveedores externos

D-018.4 conserva el historial en Legion. Cada turno se inicia en una carpeta temporal con texto por entrada estándar. Cabra sigue siendo la opción local predeterminada. Las otras opciones utilizan ejecutables instalados y autenticados por el usuario y pueden consumir cuota. La CLI del proveedor conserva sus propias políticas sobre datos y sesiones. Los ensayos de esta entrega usan simuladores.

| `--provider` | `--model` | Eventos visibles |
|---|---|---|
| `claude` | Alias o ID de Claude Code | Fragmentos de texto y sufijo final sin duplicar la respuesta |
| `opencode` | `opencode/<id>` u `opencode-go/<id>` | Bloques de texto JSON de OpenCode |
| `codex` | ID de modelo de Codex | Mensajes de asistente completados. Un turno puede producir un único bloque |

El esfuerzo opcional `--effort low|medium|high` se pasa al adaptador. Omitirlo conserva el valor predeterminado del proveedor. Comprueba que tu modelo admite el nivel elegido. Las referencias de formato son [Claude Code](https://code.claude.com/docs/en/cli-reference), [OpenCode](https://opencode.ai/docs/cli/) y [Codex](https://developers.openai.com/codex/noninteractive/).

**Permisos de la CLI.** Inicia el host con `--issue-chat` por cada turno que quieras autorizar. Cada opción imprime un UUID privado. Lee las líneas desde una tubería privada sin registrarlas. El cliente debe negociar `workspace`, `chat` y `external_chat` con ese permiso y utilizar `send_provider` una sola vez. Un intento inválido también consume la autorización. No habilita ciclos, aprobaciones ni commits. Para reponer los comprobantes estáticos de la CLI, reinicia el host cuando termine el trabajo pendiente. El [controlador de escritorio](#sesion-persistente) puede autorizar cada turno en caliente. La CLI en frío usa la selección explícita del proveedor sin este mecanismo del host.

**Ejemplo de un turno real con Claude en macOS**. Ejecutar en zsh o bash desde la raíz tras compilar ambos binarios. Desactiva el trazado de comandos. El segundo bloque envía el mensaje al proveedor.

```sh
set +x
profile=$(mktemp -d /tmp/legion-chat.XXXXXXXX)
read -r ticket < <(./target/debug/legion-host --profile "$profile" --issue-chat)
legion_chat() { ./target/debug/legion --host-profile "$profile" thread "$@"; }
id=$(legion_chat new "Ensayo" | tr -d '"')
```

```sh
printf '%s\n' "$ticket" | legion_chat send "$id" "Responde hola" --provider claude --model sonnet --effort low
unset ticket
legion_chat watch "$id" --after 0
```

Para otro proveedor cambia el par proveedor y modelo y utiliza un permiso nuevo. Para reconectar usa solo `watch` con el último cursor procesado. Para detener el turno desde otra conexión usa `stop ID --key UUID` con la clave del acuse de envío, distinta del permiso privado.

En Unix, el chat y la consulta explícita de versiones ejecutan cada proveedor en un grupo de procesos privado. Legion cierra el grupo cuando termina la operación, también al recibir una salida inválida o agotar el tiempo. En el chat alojado, el proceso auxiliar vigila la conexión con el host para cerrar el grupo si se cancela el turno o cae el host. Esto cubre los descendientes que permanecen en el grupo. La desconexión de la interfaz permite seguir el turno desde otro cliente.

En chat y ciclos alojados en Unix, si está activada la descarga de Ollama local, un proceso independiente conserva el bloqueo de la API local mientras solicita `keep_alive: 0` al terminar o cancelar. La petición tiene un límite de 15 segundos. El estado cancelado confirma el cierre del turno en Legion. La liberación efectiva de memoria depende de Ollama. Mientras termina la limpieza, otra tarea local puede encontrar el bloqueo ocupado.

**Contexto.** Por defecto el modo en vivo envía el texto actual. Con `--history` también comparte hasta 16 KiB de intercambios completos recientes desde el último borrado o resumen, incluso si pertenecen a otro proveedor. Al construir ese contexto revisa como máximo 512 eventos y 64 KiB de registros. El historial omite herramientas, turnos incompletos, adjuntos anteriores y fuentes del grafo. El prompt completo se limita a 32 KiB. Al cambiar de proveedor, revisa el historial antes de autorizar su envío.

### Adjuntos en el chat en vivo

Al compartir adjuntos, la CLI avisa por la salida de errores y mantiene el JSON de la vista previa en la salida estándar. Algunas rutas de configuración reciben un aviso adicional. Revisa siempre el contenido completo. Un nombre corriente también puede ocultar credenciales.

El límite por adjunto es de 8 KiB. La [paginación](#paginas-ipc) conserva el texto completo de la vista previa y la huella de confirmación. Si el mensaje con historial y archivos supera los 32 KiB, reduce el contexto y solicita otra vista previa. El host rechaza el exceso antes de registrar el turno o consultar al proveedor.

Con el host activo, `--attach` conserva la ruta como referencia local. Por defecto el modelo no recibe ni la ruta ni el contenido. Para compartir, prepara el primer bloque del ejemplo anterior con un permiso nuevo y elige un archivo de texto sin secretos. Esta vista previa muestra el contexto completo en tu terminal sin gastar el permiso ni llamar al modelo.

```sh
legion_chat draft "$id" "Resume este archivo" --attach notas.md
legion_chat send "$id" --provider claude --model sonnet --share-files --preview
```

Revisa `provider` y `prompt`. Si aceptas, pega el valor de `confirmation` cuando lo pida `read`. Este paso sí realiza una llamada externa.

```sh
read -r huella
printf '%s\n' "$ticket" | legion_chat send "$id" --provider claude --model sonnet --share-files --confirm-context "$huella"
unset ticket huella
```

También puedes indicar texto y rutas en los dos comandos de envío. Repite las mismas opciones, incluido `--history` si lo elegiste. La huella vincula el proyecto, hilo, secuencia, destino, rutas y contexto exacto. Si cambian, revisa otra vista previa. El permiso de envío se consume al intentar la operación. La huella evita enviar contenido distinto del revisado y el permiso autoriza la llamada. La CLI en frío mantiene su opción explícita `--share-files` sin el intercambio de permisos del host.

El cliente lee hasta ocho archivos UTF-8 de 8 KiB cada uno y envía la instantánea al host local. Se rechazan rutas sensibles, enlaces simbólicos en Unix y bytes nulos. La CLI reúne todas las páginas antes de mostrar la vista previa. Si cambian el historial o los archivos, vuelve a revisar y confirmar el mensaje. Revisa también los archivos permitidos por si contienen secretos.

En el protocolo v1, `chat.preview_provider` permite usar `send_provider` con `preview=true`. La respuesta `chat_preview` contiene la huella y el prompt. `chat.share_files` requiere `external_chat`. Para texto en línea se indican las rutas en `context.attachments`. Para un borrador se usan las ya guardadas. Si se comparte contenido, `context.files` incluye cada par `path` y `text` en ese orden. El envío exige `context.confirmation`. El host nunca abre esas rutas. El evento guarda las referencias, `shared_files` y una huella para deduplicación, sin almacenar los textos de los archivos. El proveedor puede citarlos en su respuesta, que sí se conserva.

**Validación sin cuota.** Tras `cargo build --workspace --locked`, ejecuta `cargo test --locked -p legion-host --test contracts providers:: -- --ignored`. Los ejecutables de prueba se crean en un directorio temporal.

## Capacidades de los adaptadores

D-019.1 añade una consulta opcional al protocolo v1. El catálogo describe el soporte implementado en Legion. La instalación local, la autenticación, las capacidades reales del modelo, la cuota disponible y los permisos de la sesión se comprueban por separado.

1. Negocia la capacidad de motor `providers` en el host normal. Comprueba que `providers.list` aparece en la respuesta. Esta consulta no requiere permiso de ejecución ni de aprobación.
2. Envía `{"op":"providers"}` como comando de una petición v1. La respuesta `providers` contiene `catalog.schema` igual a `v1` y un mapa `catalog.profiles`. El cliente no puede enviar perfiles ni modificar el catálogo.
3. En la terminal, usa `legion --host-profile RUTA providers` para consultar un host activo. Añade `--db ARCHIVO` si usa otra base. Sin perfil, `legion providers` consulta el catálogo del binario local. Ninguna de estas consultas necesita abrir SQLite, lanzar una CLI o leer credenciales.

D-019.2 añade `providers.check` a la misma negociación. Si está disponible, envía `{"op":"provider_check","query":{"adapter":"opencode","role":"chat","model":"opencode-go/test","effort":"low"}}`. El host devuelve `availability.runtime` (`builtin`, `located` o `missing`) y `availability.model` (`not_requested` o `unverified`). La consulta usa el entorno del host y omite rutas y credenciales. Solo el chat acepta `effort`. La CLI usa `chat` si omites `--role`.

El envío requiere su propia autorización. Si falta el ejecutable, Legion devuelve `provider_unavailable` antes de registrar un turno nuevo. En ciclos fijos comprueba ambos extremos antes de iniciar el trabajo. Una repetición con la misma clave conserva las reglas de idempotencia aunque desaparezca la CLI.

D-019.3 añade `team.default_worker` opcional en `settings` y el agente directo `deepseek`. Los equipos anteriores se leen sin preferencia. Al guardar el equipo, la CLI y el host quitan espacios de los extremos y convierten las letras ASCII a minúsculas en los perfiles del coordinador, los ejecutores y el ejecutor preferido. El preferido debe pertenecer al equipo y tener permiso y capacidad para ejecutar. En ciclos mixtos se resuelve primero el ejecutor explícito de la tarea, luego el preferido y finalmente el único candidato compatible. Si hay varios sin elección, usa `mode plan` para consultar `choose_worker` y especifica `--worker`. El plan describe roles del contrato. Para comprobar instalaciones usa `providers.check`. La selección del chat con `--provider project` solicita `settings`, `chat`, `workspace` y `external_chat` en la misma conexión. El turno conserva el destino concreto.

| Filtro `--role` | Alcance del contrato actual |
|---|---|
| `direct` | Lanzar la CLI propia de Claude Code, Codex, OpenCode, Antigravity o DeepSeek Harness. |
| `chat` | Chat persistente, lectura desde el registro y cancelación del turno en Legion. Cabra emite bloques, Claude fragmentos, OpenCode bloques y Codex mensajes completos. |
| `cycle_coordinator` | Planificación y revisión en equipos mediante api, claude, codex u opencode. Se conserva Claude nativo. |
| `executor` | Los cuatro adaptadores de ciclo pueden proponer ediciones sin permiso de escritura. El campo opcional participate solo permite seleccionar al propio coordinador como worker para ese encargo. |
| `reviewer` | Por defecto revisa el coordinador. Un tercer miembro requiere reviewer en formato adaptador/modelo, share_diff y attempts igual a 1. |
| `tool_coordinator` | Requiere asignación y herramientas de Legion en un perfil local o verificado. Ningún adaptador de serie satisface hoy ese contrato. |

`legion providers codex --role executor` devuelve el perfil si admite el rol. Una clave inexistente produce `unknown_provider`, un perfil incompatible produce `unsupported_role` y una opción inválida produce `invalid_request`. Un rol individual no garantiza que cualquier par de adaptadores pueda formar equipo. La selección final también comprueba la ruta implementada y los ejecutores permitidos por el proyecto.

`evidence` distingue perfiles pendientes, lanzadores, ejecución local, ensayos de CLI simulados y perfiles verificados. `chat_efforts` describe las opciones del chat, no las del ciclo. `resume_from_log` recupera eventos de Legion y no implica reanudar una sesión privada del proveedor. `usage: unknown` indica ausencia de datos de consumo. Cabra figura como `not_metered`. El catálogo no contiene tokens ni saldos.

Prueba sin cuentas ni red después de compilar el workspace.

```sh
cargo build --workspace --locked
cargo test --locked -p legion-host --test contracts capabilities:: -- --include-ignored
```

### D-019.6

En un ciclo de equipo del host sin `--reviewer`, pide `cycle pause ID` mientras se planifica o implementa. La confirmación registra la petición. Espera a que `history ID` muestre `paused` tras verificar el parche. La desconexión del cliente y el reinicio del host conservan esa pausa. Si cambia el equipo antes de revisar, también se pausa. Restaura la configuración original o cancela con `cycle cancel ID`.

Usa `cycle switch ID --coordinator claude/sonnet --share-diff` para encargar la revisión final a un tercer miembro autorizado como coordinador y revisor. Sustituye el ejemplo por un modelo disponible. Tanto `pause` como `switch` y `cancel` necesitan su propia credencial `run` por stdin y el mismo perfil. El cambio solo vale para ese ciclo. En IPC son acciones `pause` con `goal` y `switch` con `goal`, `coordinator` y `share_diff`.

El host vuelve a comprobar la base y registra el envío antes de llamar al proveedor. El paquete contiene objetivo, diff con contexto y resumen de pruebas, hasta 64 KiB. La tabla local `cycle_checkpoints` queda fuera de las exportaciones portables. Una caída tras autorizar el envío marca la revisión incierta como fallida y bloquea la repetición. Una revisión favorable deja el ciclo en `review` para decisión humana. El relevo nunca concede permisos de aprobación ni de escritorio.

<a id="concurrencia"></a>
## D-023.1 · Concurrencia entre proyectos

El host sigue siendo propietario del catálogo SQLite. Toma una instantánea del estado necesario, libera el bloqueo durante la inspección de herramientas y las operaciones de Git, y comprueba el estado al volver. Para aplicar un parche valida la propuesta aprobada, registra la intención en una transacción, vuelve a comprobar la base al escribir y verifica el resultado antes de registrar la aplicación. Una caída con resultado incierto conserva la intención para su reconciliación.

El host admite hasta cuatro operaciones simultáneas por proyecto y dieciséis en total en el grupo de chat, ciclos, inspección de instancias y Git. Un ciclo ocupa una plaza aunque delegue varias subtareas. La saturación devuelve `profile_busy`. Las escrituras de archivos, Git y parches comparten una exclusión por proyecto y una colisión devuelve `task_conflict`. Las consultas de historial y las cancelaciones siguen disponibles. Si se ha consumido un permiso de un solo uso, hay que renovarlo antes de reintentar.

La prueba local mide la creación de un objetivo en B dentro del host mientras se retiene una inspección en A hasta dos segundos. El criterio es que B responda en menos de un segundo. La prueba de contrato desconecta a cuatro clientes, verifica que otro proyecto termina su respuesta, provoca el fallo de los trabajadores simulados y reintenta el turno rechazado.

```sh
cargo test --locked -p legion-host --bin legion-host slow_probe -- --nocapture
cargo test --locked -p legion-host --test contracts saturated_project -- --ignored
cargo test --locked -p legion --lib store::cycles
```

<a id="sesion-persistente"></a>
## D-023.2 y D-024.16 · Sesión persistente y permisos por proyecto

En la pestaña Legion, selecciona una carpeta y pulsa «Probar chat local» para crear un hilo de diagnóstico con Cabra. El cliente conserva el identificador de hilo y la última secuencia leída en memoria. Si se corta el socket, vuelve a leer los eventos posteriores con `chat.event` y `after`. Nunca reenvía el turno. Cerrar la aplicación descarta el cursor de la ventana. El historial permanece en Legion.

### Recuperación del control local

El lanzador de macOS inicia `legion-host --profile RUTA --issue-desktop --renew-desktop` con dos tuberías privadas. Este modo es exclusivo del lanzador. No se combina con la emisión de credenciales estáticas para la CLI. La opción `--issue-desktop` por sí sola mantiene el arranque de un solo uso.

1. El host entrega un UUID por la salida privada. El cliente comprueba que el PID del extremo del socket corresponde a su auxiliar y presenta la prueba en `negotiate`. Solicita `workspace` y `session_control`, además de `chat` si quiere autorizar envíos externos.
2. Si se corta el socket, el lanzador conserva las tuberías y escribe `renew` seguido de LF en la entrada privada. La renovación invalida la prueba pendiente, revoca el controlador anterior y cierra su socket. La nueva prueba es válida una sola vez durante 60 segundos. Nunca se registra, se guarda en SQLite ni se comparte con los proveedores.
3. Tras negociar de nuevo, consulta `session_status` y reanuda la lectura desde el cursor. No repitas automáticamente un turno ni una escritura cuya respuesta se perdió. Comprueba primero el estado del trabajo ya admitido.
4. Mientras el proceso lanzador conserva las tuberías, puede recuperar el control incluso en segundo plano. Si el lanzador termina, un cliente nuevo puede leer los datos ordinarios pero necesita otro arranque autorizado para controlar el host. Conocer la ruta del perfil, el PID o el UUID de proyecto no otorga esa autoridad.

### Autorización en una conexión de escritorio

`session_status` devuelve las capacidades negociadas en `granted`, los permisos que se pueden solicitar en `requestable` y la autorización actual en `active`. Esta última contiene proyecto, permiso, acciones, uso único y milisegundos restantes. Consultar el estado no amplía el plazo.

La interfaz debe pedir consentimiento antes de transmitir `request_permission`. Por ejemplo, para permitir guardar un archivo existente envía el siguiente comando dentro de la solicitud v1.

```json
{"op":"request_permission","project":"9db83f8b-c397-4d58-9ed2-dce257bf8da8","permission":"file_write"}
```

El host verifica la identidad de la raíz y sustituye la autorización anterior. Solo hay una activa por controlador. Dura hasta 60 segundos medidos con reloj monotónico. Una operación de un uso consume la autorización al admitir el intento, incluso si falla. Una operación distinta o sobre otro proyecto se deniega sin consumirla. Legion sigue comprobando la base del parche y la confirmación de los cambios.

| Permiso | Alcance |
|---|---|
| `files`, `file_write` | Listar y leer durante el plazo, o guardar una vez con la revisión del archivo. |
| `git` | Estado, diferencias y previsualización, sin confirmar cambios. |
| `stage`, `unstage`, `commit`, `publish` | Una confirmación del tipo elegido. Obtener la previsualización conserva el permiso. |
| `terminal` | Una PTY por proyecto, hasta ocho simultáneas por controlador. Para volver a una PTY tras cambiar de permiso o vencer el plazo, vuelve a autorizar su proyecto. Cerrar la PTY consume el permiso. |
| `external_chat` | Un envío a proveedor. La vista previa se obtiene con `chat`. El permiso de envío no sustituye la confirmación de adjuntos. |
| `run`, `pause`, `continue`, `switch`, `cancel`, `policy` | Una acción de ciclo concreta. El trabajo admitido puede continuar tras perder la conexión. |
| `approve`, `reject`, `apply` | Una decisión. Aplicar y confirmar una reconciliación requieren `apply`. |
| `usage`, `refresh_usage` | Lectura de caché durante el plazo o un refresco. |
| `instances`, `register_instance`, `remove_instance`, `reconcile_instance` | Consultar las instancias o efectuar una modificación específica. |
| `open_external`, `reveal`, `computer_use` | Autorizar un destino para el cliente local o la simulación del reloj. No se controla el escritorio real. |

Desde M3.5, `release_permission` libera el permiso activo del controlador sin cerrar las PTY. Para volver a usarlas se necesita otro permiso de terminal del proyecto correspondiente. `revoke_permission` descarta el permiso activo y cierra las PTY de esa conexión. Desconectar o renovar el controlador también las cierra. `background` cambia el reposo del host de dos a 300 segundos, una vez terminados los trabajos activos y las [esperas automáticas](#mantenimiento). La preferencia del host sobrevive a la pérdida de conexión. El controlador recuperado puede desactivarla.

**Comprobación local.** Ejecuta `cargo test --locked -p legion-host --test contracts session:: -- --include-ignored --test-threads=1`. El recorrido en macOS usa dos proyectos, Git y PTY temporales, dos turnos externos simulados, consultas de cuota locales y un ciclo con verificación real y rechazo del parche. Tras compilar el diagnóstico, `--probe-session --profile RUTA_TEMPORAL` comprueba PID, cursor, renovación y pérdida de permisos sin consumir cuota.

## D-024.1 · Esperas y desconexiones

Los plazos de lectura del socket dependen de la operación. Se restaura el valor interactivo al terminar. Si falla la restauración, el cliente descarta la conexión.

| Operación | Rust | macOS |
| --- | ---: | ---: |
| Interactiva | 5 s | 4 s |
| Consulta de cuotas sin actualizar | 25 s | 4 s |
| Actualización de cuotas | 25 s | 35 s |
| Registro de instancia | 35 s | 35 s |
| Git, aplicación y reconciliación de parches | 180 s | 180 s |

El sondeo de cuenta puede tardar 15 s. Git puede combinar lecturas de 10 s con un hook o una publicación de hasta 90 s. Ante `operation_uncertain`, comprueba el estado antes de repetir una escritura.

Mientras el canal privado de renovación siga abierto, el host admite hasta 120 s de inactividad para conectar o reconectar. Esto no amplía la vigencia de los permisos. Tras caducar un permiso de terminal, la misma sesión puede renovarlo y recuperar su terminal si el proyecto sigue siendo válido. Una desconexión real cierra las terminales de esa sesión y exige permisos nuevos.

En el modo de diagnóstico con `--chat-db`, un turno activo envía `chat_pending` cada dos segundos de silencio. El cursor permanece en el último evento entregado. Un lector desconectado no cancela el turno.

<a id="memoria-reanudacion"></a>
## D-024.3 · Memoria y reloj al reanudar

En ciclos con delegación y `--recall`, el punto de control guarda una huella SHA-256 de los hechos ordenados que recibió el coordinador, incluso cuando la selección estaba vacía. Al continuar, el host repite la consulta en el mismo proyecto con los límites originales de dos saltos, doce hechos y 2048 bytes. Un cambio ajeno a la selección permite continuar. Los subagentes siguen recibiendo solo su encargo y sus archivos editables.

Si la selección cambia, `memory_conflict` mantiene el ciclo en pausa y conserva el punto de control. Se puede recuperar la selección original y volver a intentar la continuación o cancelar e iniciar otro ciclo. Los puntos manuales anteriores con consulta y sin huella requieren cancelar y empezar de nuevo. Los ciclos sin consulta siguen sin incorporar memoria.

Si el reloj no puede iniciar un tramo, incluso por tiempo agotado, el host registra el motivo, marca el ciclo como `failed` y devuelve `clock_start_failed` al iniciar, continuar o cambiar de coordinador. Ningún agente arranca en ese tramo. Consulta el historial para ver el motivo. Repetir la clave inicial identifica el ciclo existente.

<a id="limite-sesiones"></a>
## D-024.4 · Límite de sesiones

Cada host admite hasta 32 conexiones simultáneas, incluidas las que aún negocian permisos. Al superar ese límite responde con `connection_limit`, registra un aviso local por episodio de saturación y cierra la conexión adicional sin consumir credenciales ni abrir una sesión. Los clientes conectados conservan su sesión. Al cerrar una conexión se puede volver a negociar con el mismo host.

El host intenta leer el identificador de la primera petición en una única lectura con una espera de 10 ms. Si todavía no hay una trama completa, puede devolver `request: null`. El cliente acepta esta excepción únicamente para `connection_limit` durante el saludo inicial con la versión correcta. Si la respuesta incluye identificador, debe coincidir con la petición.

<a id="mantenimiento"></a>
## D-024.23 · Mantenimiento y diagnóstico

Para hacer una [copia en frío](PORTABILIDAD.md), deja que terminen los trabajos del perfil y cierra sus clientes. Si hay una espera automática de cuota pendiente en una ruta autorizada, el host sigue activo aunque se cierre la ventana. Si necesitas la copia antes, pausa ese objetivo con permiso, desconecta el cliente y espera el plazo de reposo. El host detiene el planificador y espera a que termine antes de liberar el perfil. Una autorización `--quota-root` sin trabajo pendiente permite el cierre normal. Al volver a abrir el proyecto, reanuda los objetivos que hayas pausado.

En `watch`, guarda `after` por proyecto y tarea. Las secuencias de diagnóstico son globales y pueden tener saltos. El host compara el cursor con la última secuencia de esa tarea. En `--chat-db` utiliza la del hilo del proyecto. Si el cursor la supera, devuelve `invalid_cursor` y la conexión sigue disponible. Revisa la identidad y, si has perdido el cursor, vuelve a leer desde cero. En el último evento válido, el cliente espera si el trabajo sigue activo o recibe `end` si terminó.

Al bifurcar un chat, Legion valida la secuencia y las transiciones evento a evento y copia el historial dentro de la misma transacción SQLite. El borrador nuevo empieza vacío. Si hay una respuesta en curso, la copia termina con `interrupted` y el original puede seguir respondiendo. Otros proyectos pueden esperar mientras se ocupa el catálogo compartido.

### Repetir las mediciones en macOS

Desde la raíz, con perfiles temporales y sin llamadas a proveedores, ejecuta los siguientes comandos.

```sh
cargo build --locked -p legion-host -p legion-cli
cargo test --locked -p legion-host --test contracts -- --ignored --nocapture --test-threads=1 fork_latency_across_projects scheduler_releases_cold_backup
cargo test --locked -p legion-cli --bin legion -- verified_recent_backup --nocapture
```

La primera prueba de latencia envía una bifurcación de 30.000 eventos a A y, tras 2 ms, solicita información de un hilo de B por otra conexión. Repite tres veces y muestra mediana y máximo. La prueba de copias mide una lectura completa de 30 paquetes pequeños cifrados y una consulta con copia reciente. Los tiempos dependen del equipo, la carga y la caché del sistema.
