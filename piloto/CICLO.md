# D-011 · Ciclo autónomo de Legion

Legion recibe el objetivo y el alcance, obtiene la propuesta de Claude Code, la prueba en una copia y pide una revisión con el diff verificado. Solo el usuario puede aplicar o rechazar la propuesta final. La prueba D-011 utiliza el [reloj de Rust](ciclo) y es independiente del piloto D-001 de Node.

## Relevo de revisión en un ciclo mixto

Ejemplo para un proyecto Rust con una función de reloj en `src/lib.rs`. El primer comando sustituye el equipo de ese proyecto. El segundo consume cuota en tres servicios. Revisa antes el alcance de los datos.

```sh
legion mode team --coordinator opencode --worker codex --worker claude
legion cycle run 'Formatea minutos y segundos con dos dígitos' \
  --file src/lib.rs --key reloj-relevo-1 --attempts 1 \
  --coordinator-model opencode-go/deepseek-v4.1-flash-fast \
  --worker codex --worker-model gpt-6-luna \
  --reviewer claude/sonnet --share-diff --record-versions
```

Con un host activo, usa `--host-profile RUTA` y el permiso `run` de un uso por stdin para el ciclo. Consulta [IPC](IPC.md). El modelo de OpenCode planifica, Codex propone ediciones y Legion verifica en una copia. Claude recibe solo el objetivo, el resumen de pruebas y el diff con contexto (JSON limitado a 64 KiB). El revisor no recibe por separado los originales, el plan, los adjuntos de contexto, el grafo ni las sesiones anteriores. El diff puede contener información privada. No habilites `--share-diff` si no quieres enviarlo.

El host y el proceso de trabajo validan el equipo, el modelo y el permiso de envío. El historial incluye la huella SHA-256 del diff y el modelo observado cuando responde. `--record-versions` añade una consulta local opcional por CLI antes de planificar. Si falla la revisión o pide cambios, el ciclo se detiene sin aplicar ni repetir. Una nueva clave puede consumir cuota de nuevo. La revisión favorable deja la propuesta pendiente de aprobación humana. Sin `--reviewer` se conserva el flujo anterior.

## Preparación

Esta versión funciona en macOS con Cargo, rustfmt, Clippy, Git, Claude Code y las utilidades de aislamiento y tiempo límite del sistema. El piloto Rust necesita Cargo.toml y Cargo.lock. Para proyectos mixtos consulta [Project Discovery](DISCOVERY.md). Las dependencias deben estar disponibles localmente para Cargo. Si el entorno no admite el aislamiento, el ciclo se detiene. Claude Code requiere una sesión válida. Cada intento puede gastar cuota de coordinación, implementación y revisión.

Desde la raíz de Daedalus, configura la carpeta de ensayo una sola vez. Si ya tiene el perfil adecuado, conserva la configuración existente.

```sh
./target/release/legion --project piloto/ciclo mode direct claude --model opus --executor sonnet
./target/release/legion --project piloto/ciclo effort auto --levels low,medium,high --executor-levels low,low,medium
```

Para trabajar con un solo modelo omite `--executor sonnet`. En ese caso el mismo modelo propone y hace la revisión en una consulta distinta. Esta variante constituye autorrevisión. D-011 usa Claude Code directo. Para equipos con OpenCode, consulta D-012.

## Ejecutar un encargo

```sh
./target/release/legion --project piloto/ciclo cycle run \
  "Analiza el fallo del reloj, corrige los dos archivos y verifica las pruebas. resumen debe devolver Duración · MM:SS por debajo de una hora y Duración · HH:MM:SS desde una hora, con mínimo dos dígitos por campo, horas sin reiniciar y sin desbordamientos para u64. Conserva la API." \
  --file src/lib.rs --file src/reloj.rs --context tests/reloj.rs \
  --key d011-v1 --attempts 3
```

- `--file` permite modificar fuentes existentes (Rust bajo src, Python, JS/TS y Go) fuera de las pruebas. Se puede repetir. Usa `--context` para adjuntar pruebas o fuentes de solo lectura. Quedan fuera los archivos nuevos, el borrado, los manifiestos y los cambios de dependencias.
- `--key` identifica el encargo dentro de la carpeta. Repetir la misma petición recupera el registro sin iniciar los modelos. Para otro objetivo, configuración o intento independiente utiliza una clave nueva. Si una ejecución queda interrumpida en running, consulta el historial antes de iniciar otra.
- `--attempts` admite de 1 a 4 intentos. El valor inicial es 3. Cada intento parte de la misma base, con las observaciones y la propuesta anterior. Los fallos de sesión, de identidad del agente o de infraestructura pueden detenerlo antes.

## Qué se comprueba

1. Legion calcula el esfuerzo y crea una copia temporal filtrada de las fuentes, los manifiestos y la configuración de Project Discovery. Excluye carpetas ocultas, target, vendor, node_modules y dist. Rechaza enlaces simbólicos en el alcance copiado. El límite es 2048 archivos y 16 MiB de fuentes. Cada grupo de selección admite hasta 32 archivos y 128 KiB.
2. El principal planifica y delega en el ejecutor nativo. Legion verifica los eventos y la identidad de ambos. El ejecutor devuelve sustituciones literales. Legion rechaza nombres fuera del alcance, fragmentos ambiguos y propuestas vacías.
3. En una copia nueva, Legion formatea las ediciones con rustfmt de Rust 2024, compila el workspace, ejecuta las pruebas normales de Cargo y exige al menos una prueba superada. Después comprueba Clippy con advertencias como errores y el formato del workspace. Las pruebas etiquetadas como ignoradas se reservan para la validación externa. Los comandos se ejecutan sin red en el perfil de macOS, con fuentes de solo lectura y escritura limitada a la caché temporal. Cada comando dispone de 150 segundos. Los proyectos que requieran otros recursos o acceso externo pueden fallar.
4. Si el verificador falla, Legion devuelve el diagnóstico para corregir. Cuando pasa, el principal revisa el diff y los resultados en una llamada sin herramientas. Una objeción devuelve el trabajo al ejecutor mientras quede presupuesto. Si se agotan los intentos, el ciclo queda en failed sin parche aplicable.
5. Con revisión favorable, Legion guarda la propuesta en SQLite en estado review. El original permanece intacto. Los cambios se muestran en la terminal y se solicita la decisión final.

## Aprobar, aplazar o rechazar

En la terminal interactiva escribe `APLICAR` o `RECHAZAR`. Pulsa Intro para dejarlo pendiente. En modo no interactivo queda pendiente. Recupera la propuesta con el ID mostrado al terminar. En la prueba local fue el 3.

```sh
./target/release/legion --project piloto/ciclo cycle show 3
./target/release/legion --project piloto/ciclo history 3
./target/release/legion --project piloto/ciclo memory 3 --origin Ciclo
```

Las decisiones disponibles son `cycle approve ID HUELLA` y `cycle reject ID`. Usa el mismo proyecto y la misma base. La huella que muestra `cycle show` identifica la propuesta. Legion vuelve a calcular SHA-256 sobre el contenido de la copia y comprueba la referencia y el commit si la raíz elegida contiene .git. Si ha cambiado la base, hay que generar otra propuesta. Se valida con `git apply --check` antes de aplicar. Se conserva el índice y no se hace commit ni push. La escritura de archivos y SQLite son operaciones distintas. Si hay una interrupción durante la aplicación, revisa el árbol de trabajo antes de repetir.

## Datos y límites

Claude Code recibe el objetivo, los archivos seleccionados y, cuando corresponda, el diff, los diagnósticos acotados del compilador o las pruebas y la propuesta anterior. Los diagnósticos pueden incluir fragmentos de otros archivos. Evita secretos. El historial local incluye plan, decisiones, resultados y parche. El perfil de aislamiento solo se aplica al verificador de Rust. El cliente de Claude Code usa su propia autenticación para comunicarse con el proveedor.

## Resultado del ensayo

El 16 de diciembre de 2026 la ejecución real solicitó high para Opus y medium para Sonnet. La traza identificó a Opus 5.5, Sonnet 5.5 y Opus 5.5 como revisor final. En el primer intento se pasó de dos pruebas fallidas a dos correctas, con siete entradas, incluido u64::MAX. El ciclo tardó 24,48 segundos hasta la revisión humana. Las rutas de reintento y aplicación se verificaron con agentes simulados y proyectos desechables. La ejecución real dejó pendiente la decisión humana.

## D-012

El [piloto de progreso](d012) parte de tres pruebas fallidas. OpenCode recibe el objetivo y las fuentes seleccionadas, redacta el encargo para Claude Code y revisa el resultado validado por Legion. La ejecución requiere las dos CLI con sesión iniciada. El esfuerzo automático del ejecutor se configura por separado. El coordinador conserva su variante predeterminada.

```sh
bin=./target/release/legion
$bin --project piloto/d012 mode team --coordinator opencode --worker claude
$bin --project piloto/d012 effort auto --levels default,default,default --executor-levels low,medium,high
$bin --project piloto/d012 cycle run 'Corrige los dos archivos Rust de progreso y verifica las pruebas. Conserva la API pública etiqueta. Si total es cero devuelve Sin total. En otro caso muestra Progreso · N% con el porcentaje entero redondeado al más cercano, empates hacia arriba y máximo 100. Usa aritmética entera exacta para todo u64 sin desbordamientos ni dependencias.' --file src/lib.rs --file src/calculo.rs --context tests/progreso.rs --coordinator-model opencode-go/deepseek-v4.1-flash-fast --worker-model sonnet --attempts 2 --key d012-go-v1 </dev/null
```

La clave identifica este encargo en esta carpeta. Recuperar la misma ejecución evita llamadas adicionales. Una clave nueva puede consumir cuota de ambos servicios. Para probar la variante gratuita usa `opencode/deepseek-v4.1-flash-free` con otra clave. Si se agota el límite, Legion se detiene sin cambiar automáticamente a Go. La elección de modelos se indica en cada encargo de equipo. Para revisar, aprobar o rechazar usa los comandos del ciclo con `--project piloto/d012` y la huella que muestra Legion.

## D-013

El [piloto de paginación](d013) usa OpenCode Go para planificar y revisar. Codex CLI recibe el encargo y los archivos seleccionados por entrada estándar en una carpeta temporal con sandbox de solo lectura y sesión efímera. Legion recoge el último mensaje, valida las sustituciones y prueba el parche en una copia. El modelo registrado es el solicitado a la CLI.

Configuración del ensayo original desde la raíz de Daedalus, con sesión iniciada en ambos servicios. Cada ejecución nueva puede consumir cuota.

```sh
bin=./target/release/legion
$bin --project piloto/d013 mode team --coordinator opencode --worker codex
$bin --project piloto/d013 effort manual --executor-effort low
$bin --project piloto/d013 cycle run 'Corrige la paginación en ambos archivos Rust. Mantén la API resumen. Si capacidad es 0 devuelve Capacidad inválida. Si no, muestra N páginas (1 página en singular). Calcula el número de páginas por división entera hacia arriba, sin desbordamientos para cualquier u64. No añadas dependencias.' --file src/lib.rs --file src/paginas.rs --context tests/paginacion.rs --coordinator-model opencode-go/deepseek-v4.1-flash-fast --worker codex --worker-model gpt-6-luna --attempts 1 --key d013-luna-v1 </dev/null
```

El ensayo original conservó el proyecto intacto. Pasaron las tres pruebas, pero Clippy detectó `manual_is_multiple_of`. Con un intento se descarta la propuesta y se omite la revisión. Para otro ensayo real hace falta una clave nueva. Si se omite `--worker`, la ruta de equipo sigue seleccionando Claude por compatibilidad y exige que esté habilitado.

Para probar localmente tanto la revisión satisfactoria como el corte por Clippy con CLI simuladas en macOS, usa `cargo test --offline --locked -p legion-cli --test cycle codex -- --include-ignored`.

### Repetición con memoria local

La primera búsqueda en el esquema 5 devolvió una lista vacía. El esquema 6 indexó la regla de Clippy de la ejecución fallida. Antes de repetir el ciclo se retiraron los ejemplos de métodos de la instrucción general. Con el mismo objetivo, esfuerzo bajo y un solo intento, se añadió `--recall paginas` y una clave nueva. DeepSeek mencionó `clippy::manual_is_multiple_of` al delegar. Luna propuso `total.div_ceil(capacidad)`. Las tres pruebas, Clippy y formato pasaron en la copia y DeepSeek dio su visto bueno. La prueba demuestra recuperación y uso del antecedente. Una sola ejecución no permite atribuir todo el cambio de resultado a la memoria.

## D-019.5

Configura antes el endpoint de [la API compatible](../README.es.md#api-compatible-con-ollama-local). Usa una copia desechable del proyecto de paginación original de `df3eb4a` con su propia base. El ejemplo consume cuota y envía el objetivo y las fuentes seleccionadas al coordinador y al ejecutor. Ajusta los modelos a tu cuenta.

```sh
legion mode team --coordinator api --worker opencode --worker codex --default-worker opencode
legion mode plan
legion cycle run 'Corrige la paginación y conserva la API resumen y las pruebas' \
  --key d0195-demo --file src/lib.rs --file src/paginas.rs --context tests/paginacion.rs \
  --coordinator-model qwen4:iq3 --worker opencode --worker-model opencode-go/deepseek-v4.1-flash-fast \
  --reviewer codex/gpt-6-luna --share-diff --attempts 1 --record-versions
```

El revisor externo debe ser distinto del coordinador y del ejecutor. El paquete contiene solo objetivo, diff con contexto y verificación, con un máximo de 64 KiB. Un rechazo o un fallo detiene el ciclo. Sin revisor externo el coordinador revisa y puede devolver correcciones dentro del presupuesto. Al añadir `--participate --worker api` a un encargo con coordinador api, este puede ejecutar por una sola vez. Si también revisa, Legion lo indica en la propuesta. El [cambio de coordinador del ciclo](IPC.md#d-0196) requiere una pausa antes de la revisión.

## D-019.7

### Prueba real de relevo

Se usaron copias temporales de `piloto/d013` en la revisión `df3eb4a`, con tres pruebas fallidas de partida. Cada ciclo tuvo una clave propia dentro de una base aislada y un único intento. OpenCode Go con DeepSeek V4.1 Flash Fast planificó y Codex Luna implementó con esfuerzo bajo. En el primer ciclo, Clippy bloqueó el cálculo manual del resto. Se inició otro ciclo pidiendo expresamente `total.div_ceil(capacidad)` tras comprobar el cero.

En el segundo ciclo pasaron las tres pruebas y los cuatro comandos. Con el parche en pausa se cerró el host, se abrió otro con la misma base y se autorizó `cycle switch 1 --coordinator api/qwen4:iq3 --share-diff`. Qwen4 revisó el cambio en ambos archivos con un máximo de 4096 tokens de salida. Observó una comprobación duplicada del cero y recomendó comprobar la versión mínima de Rust. El ciclo terminó en `review`, sin aplicar el parche. Ollama confirmó la descarga del modelo. Esta prueba usó el flujo de D-019.6. Los reintentos de D-019.7 se prueban por separado con simuladores.

### Recuperación sin cuota

En el historial, `[invalid_json]` distingue el plan, las ediciones y la revisión. Solo los dos primeros admiten corrección automática si quedan intentos. Un equipo conserva el plan durante las correcciones del ejecutor. `[quota]`, `[timeout]`, `[context_exhausted]`, `[truncated]` e `[invalid_response]` detienen el ciclo. Los mensajes de las CLI se clasifican por señales conocidas. La causa de una salida truncada puede ser ambigua.

En macOS, tras compilar el workspace, ejecuta `cargo test --locked -p legion-cli --test cycle malformed_edits_retry_only_executor_before_switch -- --ignored`. La secuencia esperada es una planificación, dos llamadas al ejecutor y una revisión tras el reinicio. El primer envío del ejecutor devuelve JSON inválido. Para las pruebas sin red de equipos parciales y del adaptador simulado, consulta [D-005 y D-006](README.md#d-005--la-prueba-de-la-cabra-).

## D-020.1

El reparto se activa en ciclos de equipo de [Legion Host](IPC.md). Cada operación de escritura requiere una credencial `run` nueva por stdin. Usa el mismo proyecto, perfil y base para todos los comandos. El chat ordinario, la ejecución directa y los ciclos con `--reviewer` separado conservan su funcionamiento.

- `cycle policy manual` conserva el reparto fijo configurado y evita crear subagentes dinámicos. Es el valor inicial por proyecto.
- `cycle policy propose` permite gastar una llamada de planificación. Comprueba en `history ID` el motivo, destinos, archivos y dependencias. Cuando aparezca `paused`, usa `cycle continue ID` para dar paso al reparto o `cycle cancel ID` para descartarlo.
- `cycle policy auto` autoriza al coordinador a repartir los siguientes ciclos de equipo compatibles del proyecto. `--delegation manual|propose|auto|adaptive` en `cycle run` tiene prioridad para ese encargo.

Por ejemplo, con OpenCode como coordinador y Codex como ejecutor autorizado, para revisar primero el reparto de una copia de D-013 usa los siguientes argumentos tras las opciones globales de Legion. Las llamadas reales consumen cuota.

```sh
cycle run "Corrige la paginación en ambos módulos" --key paginacion-1 \
  --file src/lib.rs --file src/paginas.rs --context tests/paginacion.rs \
  --coordinator-model opencode-go/deepseek-v4.1-flash-fast \
  --worker codex --worker-model gpt-6-luna \
  --delegation propose --call-budget 5 --parallel 2
```

El destino 0 corresponde al ejecutor elegido. Se pueden autorizar hasta tres destinos adicionales del equipo con `--agent adaptador/modelo`, uno por opción. Cada uno puede recibir encargos y archivos editables elegidos por el coordinador dentro del alcance autorizado. El coordinador recibe el contexto seleccionado y puede incluir información en las instrucciones. No se envían automáticamente a los hijos el historial, los recuerdos ni archivos ajenos a su tarea. No pueden usar herramientas, delegar de nuevo ni aprobar cambios.

<a id="delegacion-m46e"></a>
**Entradas de solo lectura (M4.6.E).** En la CLI, añade `--share-inputs` si autorizas a **todos** los ejecutores del reparto a recibir los archivos de `--context`, los recuerdos seleccionados con `--recall` y los archivos completos modificados por sus dependencias directas. En la app la confirmación de `/goal` incluye ese permiso. El campo `after` del plan usa índices desde cero. Si la segunda tarea depende de la primera, puede leer su resultado con `after: [0]`. Legion comprueba el último autor guardado y omite archivos sin cambios, modificados después por otra tarea o ya incluidos en los editables de la tarea actual. Las entradas de lectura adicionales se limitan a 64 KiB por tarea y se vuelven a calcular en las reparaciones. Solo se aceptan ediciones dentro de las rutas asignadas.

El coordinador conserva contexto y recuerdos al diagnosticar. Cuando la app selecciona el mismo adaptador y modelo para coordinar y revisar, la revisión incluye también el plan, los originales y esas entradas, con el esfuerzo de revisión seleccionado. Otro modelo, incluso del mismo proveedor, recibe como revisor únicamente objetivo, diferencias y pruebas. Si también ejecuta, recibe por separado lo autorizado para esa función. El paquete de revisión del selector tiene un límite total de 64 KiB. Superarlo interrumpe el ciclo.

El presupuesto admite de 3 a 10 llamadas, con 6 de inicio. Se reservan una para planificar y otra para revisar. Cada tarea restante consume una llamada de Legion. El número de llamadas no mide tokens ni la cuota que contabiliza cada proveedor. La concurrencia va de 1 a 4, inicialmente 2. La API genérica se ejecuta en solitario para respetar la reserva local. Se exige verificación automática y se realiza un único intento del árbol, incluso si se indicó `--attempts`.

`cycle pause ID` pide una pausa en el siguiente punto de control. Si el historial indica reparto pendiente, `cycle continue ID` recupera el plan y las ediciones guardadas tras comprobar equipo, esfuerzo y base. Si el parche ya está verificado y espera coordinador, sigue [D-019.6](IPC.md#d-0196). Una caída durante una llamada en curso bloquea su repetición. Al terminar, usa `cycle show ID` para examinar la propuesta. Aplicarla requiere permisos independientes.

Pruebas locales en macOS, con tres CLI simuladas y sin consumo de modelos

```sh
cargo build --workspace --locked
cargo test --locked -p legion --lib subtasks
cargo test --locked -p legion-cli --test cycle branches_ -- --ignored --test-threads=1
```

## D-020.2

`/goal` es un comando explícito de la CLI. El texto de un chat, una respuesta de un proveedor o el título de un objetivo de la cola no lo activan. `goal add` sigue creando una entrada en la cola sin consumir cuota.

### Ejecutar un objetivo

Usa un [host local](IPC.md) con un equipo configurado. Cada comando que modifica el ciclo consume una credencial `run` nueva por stdin. El ejemplo supone una copia del piloto D-013, un equipo con el adaptador `api` como coordinador y ejecutor y un servidor de modelos configurado en el host. Sustituye el modelo por el tuyo. Las variables indican el perfil, la base y el proyecto de ese host.

```sh
legion --host-profile "$PERFIL" --db "$BD" --project "$PROYECTO" \
  /goal "Corrige la paginación sin cambiar la firma de resumen" \
  --key paginacion-2 --file src/lib.rs --file src/paginas.rs \
  --context tests/paginacion.rs --coordinator-model qwen4:iq3 \
  --worker api --worker-model qwen4:iq3 --participate \
  --delegation auto --attempts 2 --call-budget 6 --parallel 1
```

Para empezar con una confirmación elige `--delegation propose`. Si omites la opción, se respeta la política del equipo. En un proyecto manual, pedir `/goal` explícitamente presenta el plan para confirmación. El ciclo fijo sigue disponible en `cycle run`. Usa `/goal run "objetivo"` cuando el título coincida con un subcomando.

| Comando con el mismo perfil y proyecto | Resultado |
|---|---|
| `/goal status ID` | Consulta eventos, reparto, avances y comprobaciones. |
| `/goal pause ID` | Solicita una pausa al confirmar el siguiente punto de control. |
| `/goal resume ID` | Autoriza el plan o reanuda el trabajo pausado con la misma base, equipo y esfuerzo. |
| `/goal clear ID` o `/goal cancel ID` | Cancela un objetivo activo o pausado y conserva historial y archivos. |
| `/goal show ID` | Recupera la revisión completa, el diff y la huella. |

El presupuesto reserva una llamada para planificar, una por tarea y otra para revisar. Si falla la verificación, hacen falta dos llamadas adicionales para diagnosticar y corregir. Solo se puede seleccionar una tarea existente con su ejecutor y archivos originales. El coordinador recibe el diagnóstico y la propuesta actual. El hijo recibe el encargo, la instrucción, sus archivos y las entradas de lectura que se hayan autorizado. La aprobación del reparto autoriza esas correcciones dentro de los límites. `--attempts` admite de 1 a 4 verificaciones, con 3 de inicio. El presupuesto de llamadas limita también esos intentos.

Una corrección vacía, repetida, fuera de alcance o sin presupuesto detiene el ciclo. Una revisión automática desfavorable también consume una llamada. Si quedan tres llamadas y otro intento, Legion puede diagnosticar, corregir y solicitar una nueva revisión. Un rechazo humano es definitivo. Una respuesta incierta o ilegible nunca inicia otra llamada. Las pausas confirmadas sobreviven a un reinicio. Si el host cae durante una llamada incierta, Legion bloquea la repetición automática. El estado `review` exige una decisión humana mediante los comandos de aprobación de [D-017](IPC.md). El objetivo nunca aplica, confirma en Git ni publica por sí mismo.

Para reproducir la aceptación con proveedores simulados en macOS, ejecuta `cargo build --workspace --locked` y después `cargo test --locked -p legion-cli --test cycle slash_goal -- --ignored --test-threads=1`.

<a id="d-0203"></a>
### D-020.3 · Recuperar un objetivo tras una caída

Consulta `/goal status ID` y el historial antes de decidir. El host registra el estado y el evento en una transacción SQLite antes de autorizar cada envío. Reiniciar el host por sí solo consume cero llamadas.

| Último punto registrado | Qué hacer |
| --- | --- |
| Plan o grupo guardado en un punto seguro, incluida la verificación local | Usa `/goal resume ID` con un permiso nuevo. Legion comprueba la base y el equipo, conserva el gasto registrado y omite los grupos terminados. Las pruebas locales se repiten antes de revisar. |
| Envío autorizado sin resultado confirmado | Inspecciona el historial. El proveedor pudo haber cobrado la llamada. Legion bloquea todo el grupo, incluso si algún hijo ya respondió. Usa `/goal clear ID` y crea otro objetivo con una clave nueva si procede. |
| Propuesta repetida, diff ya rechazado o diagnóstico repetido tras corregir | Revisa la causa y cierra con `/goal clear ID`. Reformula el encargo antes de volver a intentarlo. |

La detección compara conjuntos de nombres de pruebas fallidas en formatos reconocidos de Rust, pytest, Go y TAP, ciertos diagnósticos de Rust y rechazos del revisor con espacios normalizados. La huella sobrevive a una pausa. Un test puede seguir fallando por otro motivo y provocar una parada conservadora. Un resumen genérico por sí solo no activa esta regla. Los límites de intentos y llamadas siguen vigentes.

Los ciclos antiguos sin registro previo de envío conservan el tratamiento de fallo tras una caída. El protocolo privado entre el host y el ejecutor requiere recompilar ambos.

<a id="d-0204"></a>
### D-020.4 · Comparar el ciclo fijo y /goal

En macOS, con Python 3, el entorno de pruebas de Legion y las dependencias de Cargo en caché, ejecuta desde la raíz del proyecto el siguiente comando.

```sh
python3 piloto/comparar_ciclos.py --rounds 4
```

Cada ronda compara cinco pares de ejecuciones en directorios nuevos. El orden de los modos se invierte entre rondas. Se usa el mismo reloj averiado, dos archivos editables, pruebas de solo lectura y el mismo límite de intentos en cada par. El ciclo fijo usa `cycle run --delegation manual`. El otro usa `/goal --delegation auto --call-budget 10` para que el presupuesto de llamadas no decida el resultado.

El host, el socket, la cola, el aislamiento de las pruebas, el formato, Cargo y Clippy son reales. Dos programas locales imitan las CLI de OpenCode y Codex y entregan cambios predeterminados. La prueba compara la huella del diff enviado a revisión y exige que coincida en cada par resuelto. Nunca aplica el parche.

- `clean` resuelve el reloj a la primera con un ejecutor.
- `repair` introduce un error y lo corrige al segundo intento.
- `stall` genera cambios distintos que fallan las mismas pruebas. El ciclo fijo agota los intentos y el autónomo se bloquea después del segundo fallo. Ninguno resuelve la tarea.
- `split` reproduce la solución directa, con una tarea por archivo en paralelo para el modo autónomo.

Los bytes de entrada corresponden al texto UTF-8 que recibe cada CLI. Los de salida cuentan la respuesta JSON útil. Los tiempos de verificación se estiman entre eventos consecutivos del host e incluyen comunicación local. El tiempo total se mide desde el envío del comando hasta observar el estado final, incluido el sondeo. Excluye la preparación del proyecto y el arranque del host. Los resultados dependen del equipo, de la caché y del tamaño de los diagnósticos. No incluyen latencia de inferencia, tokens internos, descuentos de caché ni reglas de facturación de proveedores.

#### Resultados locales sobre D-020.3

Medianas de cuatro rondas, 40 ejecuciones en total. En cada pareja aparece primero el ciclo fijo y después `/goal`. Las columnas de entrada suman los dos proveedores.

| Caso | Llamadas | Entrada (bytes) | Verificación (ms) | Total (ms) |
| --- | --- | --- | --- | --- |
| Acierto directo | 3 → 3 | 5575 → 4475 | 983 → 942,5 | 1498,5 → 1404 |
| Una corrección | 4 → 5 | 9526 → 7558 | 1677,5 → 1635 | 2188,5 → 2340,5 |
| Bucle, límite 3 | 4 → 4 | 11213 → 5177 | 2152 → 1397,5 | 2708 → 2051 |
| Bucle, límite 4 | 5 → 4 | 15167 → 5177 | 2796,5 → 1391 | 3493 → 2055 |
| Dos archivos en paralelo en `/goal` | 3 → 4 | 5575 → 4787 | 952 → 991,5 | 1383,5 → 1515 |

En los tres pares resueltos, dar el mismo peso a cada caso produce 10 llamadas frente a 12 y 20 676 frente a 16 820 bytes de entrada al sumar las medianas. En la corrección, el ejecutor recibe 990 bytes frente a 5799, pero el coordinador recibe 6568 frente a 3727 por el diagnóstico. El reparto de consumo entre cuentas importa.

En el bucle de cuatro intentos, el ejecutor pasa de cuatro llamadas a dos y el coordinador de una a dos. La parada evita dos verificaciones y reduce el tiempo local un 41,2 %. Este ahorro corresponde a abandonar trabajo estancado. Las diferencias pequeñas de latencia no predicen el rendimiento con modelos reales.

<a id="d-0205"></a>
### D-020.5 · Ejecución adaptativa

Usa `--delegation adaptive` para un solo encargo o `cycle policy adaptive` para los ciclos compatibles del proyecto. La opción explícita prevalece. El valor inicial sigue siendo `manual`. Requiere host, equipo con coordinador y ejecutor, comprobaciones automáticas y revisión por el coordinador. Cada operación de escritura necesita un permiso `run` nuevo. Este ejemplo usa los mismos parámetros de perfil y equipo que D-020.2 y puede consumir cuota.

```sh
legion --host-profile "$PERFIL" --db "$BD" --project "$PROYECTO" \
  /goal "Corrige la paginación sin cambiar la firma de resumen" \
  --key paginacion-adaptativa-1 --file src/lib.rs --file src/paginas.rs \
  --context tests/paginacion.rs --coordinator-model qwen4:iq3 \
  --worker api --worker-model qwen4:iq3 --participate \
  --delegation adaptive --attempts 3 --call-budget 6 --parallel 2
```

El host clasifica el texto del encargo con las reglas locales de esfuerzo, incluso si el esfuerzo del modelo está en manual. Cuenta únicamente los archivos editables distintos. Elige la primera opción aplicable y registra el motivo en `history ID` y `/goal status ID`.

| Condición | Ejecución |
| --- | --- |
| Tarea simple, un único intento o menos de cinco llamadas | Ciclo fijo. Reutiliza el plan y reserva una llamada de revisión antes de volver a proponer. |
| Tarea compleja con dos o más archivos, al menos seis llamadas y paralelismo de dos o más | Permite hasta el menor valor entre archivos, paralelismo y presupuesto menos cuatro. Reserva planificación, diagnóstico, corrección y revisión. |
| Resto | Una tarea autónoma con diagnóstico dirigido si falla la comprobación y hay margen. |

El presupuesto admite entre 3 y 10 llamadas, con 6 de inicio. El paralelismo admite de 1 a 4, con 2 de inicio. El coordinador puede proponer menos tareas de las permitidas. Si supera el límite, se rechaza el plan antes de enviar trabajo a los hijos. Las dependencias, escrituras sobre los mismos archivos y la reserva de la API local pueden serializar la ejecución.

**Permisos y contexto.** Activar este modo autoriza el reparto sin confirmación previa dentro del equipo y alcance indicados. El ciclo fijo envía al ejecutor el contexto de lectura y las correcciones completas. En las ramas autónomas cada hijo recibe su parte. Para exigir confirmación del plan usa `--delegation propose`. Aplicar el parche sigue requiriendo aprobación humana.

**Pausa y reinicio.** Las rutas autónomas conservan la recuperación y la detección de bucles de D-020.3. Si la ruta elegida es fija, rigen los puntos de pausa del ciclo fijo, incluido el [relevo de revisión](IPC.md#d-0196). Para exigir el recorrido autónomo usa `/goal` con `--delegation auto`. Para forzar el fijo usa `cycle run --delegation manual` sin opciones de reparto.

**Prueba del reloj.** Con el mismo encargo y parche final, una corrección costó cinco llamadas en el autónomo y cuatro con un límite adaptativo de cuatro. Se evitó el diagnóstico del coordinador, pero el ejecutor recibió más texto. El selector usa el límite configurado y no consulta la cuota comercial restante. Para repetir los ensayos sin proveedores reales en macOS, ejecuta `cargo build --workspace --locked` y `cargo test --locked -p legion-cli --test cycle adaptive -- --ignored --nocapture --test-threads=1`.

<a id="d-0206"></a>
### D-020.6 · Presupuesto de tiempo activo

Añade `--time-budget 600 --subtask-timeout 90` a un `cycle run` con host y reparto automático o a un `/goal` con reparto. El ciclo dispone de diez minutos activos. Cada grupo paralelo y cada reparación dirigida dispone de hasta 90 segundos dentro de ese saldo. Dos hijos que trabajan durante 30 segundos a la vez gastan 30 segundos del ciclo.

- `--time-budget` acepta de 1 a 3600 segundos. Por defecto el ciclo tiene 3600. El reloj incluye planificación, ejecución, verificaciones y revisión automática. Las pausas y la espera de aprobación humana quedan fuera.
- `--subtask-timeout` es opcional, de 1 segundo hasta el presupuesto total. Se aplica al grupo completo hasta guardar su resultado. Si el modo adaptativo elige la ruta fija, solo rige el reloj global. Los límites de cada proveedor siguen vigentes.
- El host conserva la configuración y el gasto al reanudar o sustituir al coordinador. En `history ID` o `/goal status ID` figura el gasto acumulado al inicio de cada tramo. Los ciclos anteriores sin registro de tiempo parten de cero.
- El reloj monotónico reserva por adelantado hasta un segundo en SQLite. Una pausa normal devuelve la fracción sobrante. Una caída brusca puede descontar hasta un segundo extra. Si vence un límite, el host detiene el grupo de procesos y registra el fallo. Repetir la clave no lanza otra ejecución.
- Estas opciones requieren el host. El chat ordinario conserva sus límites. El tiempo activo no mide la cuota del proveedor.

Para reproducir el reinicio y el cierre de dos hijos bloqueados con agentes simulados, ejecuta desde la raíz del proyecto en macOS

```sh
cargo build --workspace --locked
cargo test -p legion-cli --test cycle --locked -- --ignored --test-threads=1 branches_timeout slash_goal_time
```

<a id="diagnostico-m46d"></a>
## M4.6.D · Diagnóstico y reparación

Cuando falla un comando, Legion lee hasta 512 KiB por canal y reserva espacio para el principio y el final de cada salida. El extracto combinado admite hasta 3500 caracteres. Así conserva el error final aunque la compilación haya generado muchos avisos. Un comando exitoso con salida excesiva sigue sin acreditar pruebas.

En `/goal`, el nombre del test se combina con indicios de la causa, como la aserción o la posición del fallo. Un cambio de causa permite otra reparación si queda presupuesto. La repetición de la misma señal reconocida o de una propuesta ya probada detiene el ciclo. Cuando el formato no permite identificar la causa, siguen vigentes los límites de tiempo, llamadas e intentos.

El coordinador y los ejecutores pueden envolver una única respuesta JSON en texto o en un bloque Markdown. Las revisiones exigen una respuesta estructurada sin prosa adicional. Los comandos de herramientas y las aprobaciones no se extraen del texto libre.

- Cada paso admite como máximo `--attempts` respuestas, incluida la primera. El límite de verificaciones y el de llamadas totales siguen aplicándose.
- Con tres subtareas independientes, plan y revisión, el mínimo son cinco llamadas. Con seis, una subtarea puede corregir su JSON o el fragmento original una vez. Con cinco, se detiene si necesita una llamada extra.
- Las ediciones se validan sobre una copia. Si el fragmento falta o es ambiguo, se vuelve a pedir la edición con el texto actual. No se buscan coincidencias aproximadas. Un archivo fuera de alcance, una respuesta demasiado grande o un envío incierto no autorizan un reintento de formato.
- Los pasos completados y los reintentos se guardan en el punto de recuperación. Si la cuota se agota antes de obtener un plan válido, el host conserva el número de llamadas cobradas. Las escrituras del proyecto siguen requiriendo aprobación y aplicación explícitas.
