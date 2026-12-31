[English](README.md) · **Español**

<img src="apps/desktop/mark.png" alt="Logo de Daedalus" width="144" height="144">

# Daedalus

[Licencia MIT](LICENSE) · [Clonar y compilar](#clonar-y-compilar) · [Activar Gitleaks](#protección-de-secretos-con-gitleaks)

**Una aplicación de escritorio para macOS, Windows y Linux con una interfaz compartida y Legion como motor en Rust.**

Daedalus parte de una conversación. Puedes preguntar por una decisión de hace seis meses, encargar un cambio a otro agente y revisar el resultado junto al código y las pruebas que lo justifican.

En la interfaz prevista, cada proyecto tendrá su pestaña, sus conversaciones, su terminal y su memoria. El chat es la vista habitual. Pulsa un archivo de texto en **Archivos** para editarlo y vuelve al mismo hilo al terminar. Las diferencias solo aparecen en **Git**.

## Legion 0.1.0-dev · Primer arranque

Usa `/clock-format` en macOS para probar el formato de 24 horas en Reloj, verificarlo al reabrir y recuperar el valor anterior. Si el ensayo se interrumpe, usa `/clock-format restore`. El ajuste pertenece al perfil de ensayo del proyecto y deja intactas las preferencias del sistema.

En macOS, `/clock` prueba dos versiones de Reloj incluidas en la app. Tras una confirmación independiente, Daedalus introduce 65 segundos, pulsa Convertir y compara los resultados. Cambiar de ventana detiene el ensayo. La prueba es local y no consume cuota.

En macOS, el candado o escudo junto al modelo permite desactivar Computer Use, pedir aprobación en cada prueba (opción inicial) o autorizar automáticamente la comprobación de Reloj en este proyecto. `/computer` es local. `/computer comprobar Reloj` consulta al modelo directo y puede consumir cuota. El permiso solo cubre la ventana de ensayo. [Alcance y permisos](COMPUTER_USE.md#m42--permisos-por-proyecto-y-solicitudes-del-modelo)

Consulta las ventanas de consumo y los reinicios con `/usage`. Registra alias y confirma la actualización de Codex, OpenCode Go o Claude Code. Para gestionar cuotas en `/goal`, autoriza el proyecto al iniciar Legion y selecciona una política en cada objetivo. Consulta la [guía de cuotas](apps/desktop/README.md#cuotas-y-ventanas-de-uso).

Usa `/model` para elegir un modelo directo o `/agents` para elegir quién coordina, ejecuta y revisa, con esfuerzo por función. El selector se pliega sobre el mensaje. Abre **Equipo** en la cabecera para guardar los valores del proyecto. Usa `/providers` para consultar los adaptadores y guardar identificadores de modelo y `/effort` para ajustar el esfuerzo manual o automático. La detección local no comprueba sesiones ni cuotas.

Escribe `/` en el chat de escritorio para ver los comandos locales o `/goal Corrige la prueba que falla` para configurar un ciclo autónomo en equipo. Revisa archivos, modelos y presupuesto antes de empezar. El último objetivo queda vinculado al hilo. Aprobar y aplicar son pasos separados. Consulta los [comandos de escritorio](apps/desktop/README.md#comandos-y-objetivos).

[Compila la primera aplicación de macOS](apps/desktop/README.md) para abrir proyectos en pestañas, consultar archivos y diferencias de Git y probar el chat persistente. Cabra repite mensajes en local por defecto. Al reiniciar, Daedalus recupera las pestañas y el hilo elegido en cada proyecto. En Archivos puedes editar texto UTF-8 de hasta 128 KiB y guardar con ⌘S. Haz clic derecho para elegir otra aplicación o mostrar el archivo en Finder. En Git puedes revisar diferencias, preparar o retirar archivos, descartar cambios sin preparar de un archivo de texto tras revisarlos, hacer commit del índice y confirmar por separado la publicación en la misma rama de `origin`. En Terminal puedes elegir una shell local por proyecto. Sigue activa al ocultar el panel y dispone de los permisos de tu cuenta. Enter envía solo el mensaje al modelo seleccionado. Mayús+Enter añade una línea. Abre **Contexto** para incluir turnos anteriores, archivos del proyecto o recuerdos del grafo. Daedalus te pide revisar ese contenido antes de enviarlo. También puedes activar la confirmación de cada envío externo por proyecto. Si un adjunto cambia en disco durante la revisión, Daedalus detiene el envío para que puedas revisarlo de nuevo. [Pruebas de aceptación en macOS](apps/desktop/README.md#aceptación-m395)

En el menú de cada conversación puedes archivar el hilo, restaurarlo desde **Archivadas** o borrarlo eligiendo qué decisiones conservar. En **Memoria del proyecto** puedes añadir y corregir decisiones, fijarlas o excluirlas del próximo envío externo del chat. Las fuentes compartidas, las copias anteriores y el historial de los proveedores se conservan. [Guía de conversaciones y memoria](apps/desktop/README.md#conversaciones-y-memoria).

Legion `0.1.0-dev` queda como [candidato a alpha](piloto/d024/RESULTADOS.md#d-02424) tras 344 pruebas y 50 rondas en macOS arm64 con proveedores simulados. La publicación sigue pendiente.

### Una interfaz para tres sistemas

Abre [Mapa.html](Mapa.html) en local. Cambia entre macOS, Windows y Linux en el selector inferior. Abre la terminal, escribe un borrador y cambia de sistema. Se conservan el hilo, el proyecto, la edición y el estado de Git. «Sin foco» simula una ventana inactiva. Los controles y materiales son ilustrativos. La maqueta funciona sin conexión con datos de ejemplo.

React y TypeScript ofrecen una interfaz compartida. El primer adaptador usa AppKit y WKWebView con Legion incluido en el paquete. Los adaptadores de Windows y Linux están pendientes. [Plan de desarrollo](PLAN.md)

### Clonar y compilar

Necesitas Git, Rust estable y Cargo.

```sh
git clone https://github.com/antoniocab/Daedalus.git
cd Daedalus
```

Si vas a contribuir, [activa Gitleaks](#protección-de-secretos-con-gitleaks) antes del primer commit. Los controles se activan una vez por clon.

Compila desde la raíz del proyecto. El primer build puede descargar dependencias. SQLite se compila junto al motor.

```sh
cargo build --locked --release
./target/release/legion doctor
```

Esta guía se ha validado en macOS con Apple Silicon. Linux está pendiente de validación y Windows todavía necesita un transporte para el host. La interfaz compartida es una maqueta. Para ejecutar la CLI desde el repositorio puedes usar `cargo run --locked --bin legion --` seguido de los argumentos.

### Ciclo autónomo con aprobación final

[Project Discovery · piloto D-014](piloto/DISCOVERY.md) selecciona verificadores por componente en modo automático, manual o asistido. Para ver el plan local usa `./target/release/legion --project piloto/d014 discover`. Para ejecutar las pruebas de Rust, Python y JavaScript usa `./target/release/legion --project piloto/d014 verify`. El asesor del modo asistido requiere OpenCode. El modo automático y el manual funcionan sin ese asesor.

En macOS, `legion cycle run` puede coordinar a Opus y Sonnet en Claude Code para modificar varias fuentes. Legion compila y ejecuta las pruebas en una copia, pide una revisión, devuelve los fallos al ejecutor y deja el diff pendiente de tu decisión. También admite un solo modelo o un equipo donde OpenCode planifica y revisa y el ejecutor elegido implementa (`--worker claude` o `--worker codex`). [Guía del ciclo y ensayos D-011 a D-013](piloto/CICLO.md).

```sh
./target/release/legion cycle run --help
./target/release/legion --project piloto/ciclo cycle show 3
```

El segundo ejemplo consulta el registro de la prueba de este Mac. En otro equipo usa el ID que imprima tu ciclo. Los comandos `pilot`, `claude-test` y `delegate` mantienen sus propios recorridos.

### Capacidades de los adaptadores · D-019.2

`providers` consulta el [contrato de Legion](crates/legion-protocol/src/providers.rs) sin abrir proyectos, iniciar agentes ni consultar cuentas. Usa `doctor` para localizar ejecutables instalados.

```sh
./target/release/legion providers
./target/release/legion providers codex
./target/release/legion providers --role executor
./target/release/legion providers --role tool_coordinator
./target/release/legion providers opencode --check --role chat --model opencode-go/deepseek-v4.1-flash-fast
```

Usa `--check` para validar el rol, el identificador de modelo y el esfuerzo opcional del chat y localizar la CLI sin ejecutarla. Añade `--host-profile RUTA` antes de `providers` para consultar el entorno del host activo. Si recibes `located` y `unverified`, Legion encontró el ejecutable. El acceso a la cuenta, la disponibilidad del modelo y la cuota restante siguen sin comprobarse.

Los ciclos fijos permiten coordinar, ejecutar y revisar con `api`, `claude`, `codex` y `opencode`. Se mantiene el modo nativo de Claude. `tool_coordinator` devuelve una lista vacía hasta validar la coordinación general mediante herramientas de Legion. Las capacidades declaradas no otorgan permisos ni garantizan que un modelo concreto esté disponible. [Consulta por IPC y significado de los roles](piloto/IPC.md#capacidades-de-los-adaptadores).

### Un único agente por proyecto

```sh
./target/release/legion mode direct claude
./target/release/legion mode show
./target/release/legion chat --check
./target/release/legion chat
```

Elige `claude`, `codex`, `antigravity` ([CLI agy](https://antigravity.google/docs/cli/headless/)), `opencode` o `deepseek`. Con `--project /ruta/al/proyecto` puedes apuntar a otra carpeta en cada comando. Cada raíz conserva su propia elección. El modo inicial está sin configurar. Elige un agente antes de abrir el chat.

`doctor` muestra rutas sin iniciar programas. `chat --check` pide la versión. `chat` abre únicamente la CLI seleccionada, con los ajustes de rol que elijas, en la terminal y carpeta del proyecto. Busca en el PATH y, en macOS, también en las instalaciones conocidas de Codex, OpenCode y la extensión de Claude Code para VS Code. Puedes indicar un ejecutable de confianza con `chat --bin /ruta/absoluta` para esa sesión. Si falta, Legion se detiene.

La CLI usa su propia autenticación, permisos, configuración, historial y cuota. Legion no captura el chat ni activa otro proveedor. Solo añade instrucciones si eliges un ejecutor nativo. Este lanzador no aísla los procesos del equipo. Comprueba los permisos y las herramientas que hayas habilitado en la CLI.

### Modos por proyecto · D-019.3

```sh
./target/release/legion mode team --coordinator opencode --worker claude --worker codex --default-worker codex
./target/release/legion mode plan
./target/release/legion providers deepseek --role direct --check
```

`mode plan` muestra los roles guardados sin iniciar agentes. En ciclos mixtos, `--worker` en la tarea tiene prioridad sobre la preferencia del proyecto dentro del equipo autorizado. Sin preferencia, Legion selecciona al único ejecutor compatible o se detiene si falta elegir. La ausencia de una CLI nunca provoca un cambio de proveedor. `--participate` permite ejecutar al coordinador si el adaptador admite ese rol. Con `cycle run --participate --worker ID` puedes autorizar al coordinador para ejecutar solo esa tarea sin cambiar la política guardada.

`thread send ID "Hola" --provider project` envía un turno externo al agente directo o al coordinador del equipo. Indica `--model` salvo que hayas guardado un modelo de Claude. El host sigue exigiendo un permiso de chat de un solo uso. Si omites `--provider`, el turno sigue siendo local.

**DeepSeek Harness** solo admite lanzamiento directo. Con [dsh](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md) configurado, elige `mode direct deepseek` y usa `chat --task "…"`. Ejecuta una tarea sin interfaz en la carpeta del proyecto con los permisos y la cuota del perfil. Las solicitudes de aprobación se rechazan, pero las herramientas ya autorizadas pueden modificar archivos. Probado con CLI simulada.

### Prueba local de relevos · D-019.4

Ejecuta `./target/debug/legion relay-demo` tras compilar en modo de desarrollo con Git y Node disponibles. La demo corrige una sola vez el ejemplo del reloj en una carpeta temporal, vuelve a abrir SQLite y pasa resúmenes seleccionados entre adaptadores simulados. Comprueba que la propuesta original y sus evidencias se mantienen intactas y pendientes de revisión humana. El informe JSON muestra los relevos y la huella de la revisión. No requiere cuentas ni modelos.

Se probó por separado un ciclo real con OpenCode → Codex → Claude Code. [Criterios de aceptación](piloto/README.md#d-005--la-prueba-de-la-cabra-).

### Revisión delegada y versiones de proveedores

**D-020.2 · Objetivos autónomos.** Usa `legion /goal "objetivo"` con un host activo, equipo, archivos y permiso de ejecución. Si fallan las pruebas o el revisor automático pide cambios, Legion puede pedir una corrección al ejecutor original dentro del presupuesto. Consulta el avance con `/goal status ID` y el parche final con `/goal show ID`. Aplicarlo sigue requiriendo aprobación humana. [Ejemplo y límites](piloto/CICLO.md#d-0202).

**D-020.3 · Recuperación y detección de bucles.** Si el host cae durante las pruebas locales, usa `/goal resume ID` para verificar los cambios guardados. Los grupos completados se conservan. Si un proveedor pudo recibir una petición o se repite el mismo fallo tras una corrección, Legion bloquea los reintentos. Revisa el historial y usa `/goal clear ID` para cerrar el objetivo.

**D-020.4 · Medición de objetivos autónomos.** Ejecuta `python3 piloto/comparar_ciclos.py` en macOS con las dependencias en caché para comparar el ciclo fijo con `/goal`. La [prueba del reloj](piloto/CICLO.md#d-0204) mide llamadas, tamaño de mensajes y tiempo local con proveedores simulados y verificaciones reales de Rust. Una corrección dirigida puede añadir una llamada al coordinador aunque el ejecutor reciba menos contexto.

**D-020.5 · Ejecución adaptativa.** Actívala con `--delegation adaptive` en un ciclo de equipo o `/goal` con host, o con `cycle policy adaptive` para el proyecto. Legion elige localmente entre ciclo fijo, tarea autónoma única o reparto paralelo limitado. Consulta la decisión y el presupuesto en `history ID`. Usa `--delegation propose` si quieres aprobar el plan antes de ejecutar. [Criterios y límites](piloto/CICLO.md#d-0205).

**D-020.6 · [Presupuesto de tiempo activo](piloto/CICLO.md#d-0206).** Los ciclos con host y `/goal` conservan el gasto al reiniciar o cambiar de coordinador. Las pausas no consumen tiempo. Usa `--time-budget 600` para diez minutos en total y, si hay reparto, `--subtask-timeout 90` para cada grupo paralelo o reparación dirigida. El tiempo en paralelo cuenta una sola vez. Una caída brusca puede descontar hasta un segundo adicional.

**D-021.1 · [Archivos locales](piloto/ARCHIVOS.md).** El host y la CLI en macOS permiten listar carpetas por páginas y leer textos UTF-8 pequeños. Cada sesión necesita un permiso para una raíz. Guardar exige permiso de edición y una revisión vigente. El índice de Git queda intacto.

**D-021.2 · [Git de lectura](piloto/GIT.md).** En macOS, `--issue-git` otorga acceso a un repositorio durante una sesión. En Legion, `git status` muestra la rama, HEAD y los cambios de cada lista. Usa `git diff RUTA` para comparar la copia de trabajo con el índice y `git diff --staged RUTA` para comparar el índice con HEAD. El host identifica los binarios por separado.

**D-021.3 · [Operaciones Git](piloto/GIT.md#d-0213).** Revisa `git stage RUTA`, `git unstage RUTA`, `git commit -m MENSAJE` o `git publish` con un permiso de lectura. Repite el comando con `--confirm HUELLA` y el permiso específico de un intento. Si cambia el estado revisado, la confirmación caduca. La publicación envía la rama actual a origin sin forzar. Probado con un remoto local.

**D-021.4 · [Terminal interactiva](piloto/TERMINAL.md).** En macOS, `legion terminal` conecta con una PTY real mediante un permiso `--issue-terminal` por proyecto. El host admite cambios de tamaño, interrupción y control de procesos. La desconexión cierra la sesión. La shell utiliza tus permisos del sistema y puede acceder a archivos fuera del proyecto. El panel de escritorio queda pendiente.

**D-021.5 · [Acciones de escritorio](COMPUTER_USE.md#d-0215).** La CLI de macOS separa los permisos para abrir documentos y mostrarlos en Finder. Usa `--dry-run` para comprobar el destino sin lanzar aplicaciones. Computer Use solo actúa en un simulador de Reloj en memoria. Por defecto deniega la sesión. No captura la pantalla ni envía entradas reales.

**D-022.6 · [SQLite y cuentas de Codex](piloto/CUOTAS.md#perfiles).** El esquema 9 conserva los identificadores de instancia y crea una copia local antes de migrar un catálogo versionado. Usa `instances register NOMBRE codex --current-account` con un host autorizado y `/goal … --quota balanced --codex-profile UUID` para exigir un perfil concreto. El objetivo se pausa si cambia la cuenta de Codex o falta la identidad. Probado con cuentas simuladas.

**D-023.0 · Host autónomo.** La app de diagnóstico de macOS incluye solo `legion-host` como auxiliar. El host ejecuta el chat y los ciclos en procesos separados con [legion-runtime](crates/legion-runtime/src/lib.rs). [legion-client](crates/legion-client/src/lib.rs) comparte la comunicación local y el bloqueo de perfil. La CLI opcional conserva la administración en frío. El host necesita acceso a las herramientas de los proveedores elegidos.

**D-023.1 · [Concurrencia entre proyectos](piloto/IPC.md#concurrencia).** El host limita el trabajo simultáneo por proyecto. Otro proyecto puede seguir trabajando durante la inspección de proveedores y la comprobación de parches de Git. Antes de aplicar un cambio se vuelven a validar la aprobación y la base de archivos.

**D-024.16 · [Permisos y reconexión](piloto/IPC.md#sesion-persistente).** El cliente de diagnóstico de macOS puede recuperar el control del mismo host y continuar el chat desde su cursor. Cada permiso se limita al proyecto y la operación elegidos durante un máximo de 60 segundos. La reconexión exige una credencial nueva del lanzador y descarta los permisos anteriores. El segundo plano opcional amplía el reposo a cinco minutos.

**D-024.17 · [Recuperación de objetivos](piloto/IPC.md#objetivos-recuperables).** Un cliente nuevo recupera el encargo completo, el UUID, el hilo de origen si existe, el progreso, el cursor y las acciones disponibles. El host indica cuáles puede ejecutar esa sesión. Solo una espera programada por cuota muestra la próxima comprobación. Un objetivo cancelado nunca ofrece reintento.

**D-024.18 · [Reanudación de objetivos con cuota](piloto/CUOTAS.md#reanudacion-segura).** Una pausa previa a la autorización del envío conserva el presupuesto de llamadas. Si Legion no puede reproducir la selección original de memoria, aunque estuviera vacía, se detiene antes de consultar al modelo. Un envío incierto conserva el cargo y queda bloqueado frente a reintentos automáticos.

**D-024.19 · [IPC local paginado](piloto/IPC.md#paginas-ipc).** El cliente puede revisar y confirmar un mensaje completo repartido en varias tramas, leer y guardar documentos UTF-8 de hasta 128 KiB y recuperar todas las ventanas de cuota en un informe. Se mantienen los límites de 8 KiB por adjunto y 32 KiB para el contexto completo del chat.

**D-024.20 · [Recuperación independiente](piloto/IPC.md#recuperacion-independiente).** Un recibo dañado bloquea la aplicación pendiente en su proyecto. Los demás proyectos pueden abrirse. Si falla temporalmente el guardado del resultado, Legion reintenta la escritura local con el resultado del proceso ya terminado, sin repetir la llamada al proveedor.

**D-024.21 · [Chat e instancias](piloto/IPC.md#chat-instancias).** Cuando dos ventanas editan un borrador, Legion avisa si una intenta guardar una versión antigua y conserva la más reciente. Las respuestas parciales siguen visibles y solo los turnos completos pasan al siguiente prompt. Si falla la actualización de la lista tras modificar una instancia, el cliente puede volver a consultarla sin repetir el cambio.

**D-024.22 · [Project Discovery](piloto/DISCOVERY.md#evidencia).** Consulta qué comandos aportaron pruebas superadas en cada componente. Legion avisa si desconoce el alcance de un comando manual, descuenta las omisiones y los fallos esperados de `unittest` y formatea las fuentes Rust con la edición de cada paquete.

**D-024.23 · [Mantenimiento](piloto/IPC.md#mantenimiento).** El host libera el perfil al quedar inactivo sin esperas automáticas pendientes. Las copias simultáneas conservan sus propios archivos temporales. Si Git tiene el índice bloqueado, Legion devuelve `git_index_locked` y deja el bloqueo intacto.

**D-024 · [Aceptación del motor en macOS](piloto/d024/RESULTADOS.md).** Dos proyectos Rust temporales trabajaron en paralelo durante 50 rondas con proveedores simulados. El host aplicó 50 parches una sola vez, rechazó 49 y canceló una tarea mientras el otro proyecto terminaba. En una ronda aparte con aprobación humana, A se aplicó una vez y B se rechazó sin cambios. En la [prueba de tráfico real](piloto/d024/RESULTADOS.md#trafico-real) se muestreó un turno de esfuerzo bajo con Codex y otro con OpenCode Go. Solo se observaron sockets IP en los clientes externos.

**D-024.6 · [Aceptación local de Legion](piloto/d024/README.md).** En macOS arm64, revisa el historial con Gitleaks y ejecuta `bash piloto/d024/accept.sh` desde la raíz con las dependencias en caché. El script comprueba formato, Clippy, compilaciones con Cargo.lock, todas las pruebas del workspace incluidas las ignoradas y cuatro pilotos de aceptación. Usa proyectos temporales y agentes simulados. Añade `LEGION_ROUNDS=50` para el ensayo prolongado.

**D-024.11–13 · Cuotas, cancelación y restauración.** Solo `/goal` con host admite `--quota`. Comprueba el coordinador, el ejecutor y los destinos de `--agent` antes de planificar. Usa `--delegation propose`, `auto` o `adaptive` con `/goal`. Reserva `manual` para `cycle run`. Al cancelar con la descarga local de Ollama activada, Legion solicita liberar el modelo y mantiene el bloqueo durante la petición. Al [restaurar](piloto/PORTABILIDAD.md) un proyecto, la delegación vuelve a manual hasta que la actives con un permiso nuevo.

**D-022.4 · [Gestión automática de cuotas](piloto/CUOTAS.md#automatic).** Actívala por proyecto con `--quota-root` en el host y por objetivo con `--quota balanced|saving|night`. Legion comprueba todas las ventanas disponibles antes de cada llamada. Puede pausar y retomar el trabajo tras reiniciar. Las subtareas del objetivo se ejecutan en serie y aplicar los cambios sigue requiriendo aprobación.

**D-022.3 · [Cuotas por perfil](piloto/CUOTAS.md#usage).** `/usage` lee los límites guardados de las instancias registradas. Pasa el permiso de `--issue-usage` por la entrada estándar para leer la caché. Con `--issue-usage-refresh` y `--refresh codex`, `opencode` o `claude` consulta Codex App Server, OpenCode Go o el archivo local de estado de Claude. Los turnos del proyecto se muestran por separado.

**D-022.2 · [Registro de instancias](piloto/CUOTAS.md#registro).** Usa `instances register`, `list` y `remove` con un permiso del host por proyecto. Los identificadores sobreviven al reinicio. Los alias de Codex con `--config-profile` comparten una referencia de cuota. Usa `--current-account` para distinguir cuentas verificadas. El registro comprueba la disponibilidad local sin iniciar sesión ni invocar modelos.

**D-022.1 · [Simulador de cuotas](piloto/CUOTAS.md).** Ejecuta `legion quota-simulate` con un escenario JSON por entrada estándar para probar reservas entre instancias con ventanas de cinco horas y semanales. Usa SQLite en memoria. Las llamadas reales aún funcionan de forma independiente.

**D-021.6 · [Aceptación del motor](piloto/ACEPTACION.md).** Una prueba en macOS abre dos proyectos, interrumpe una respuesta simulada y comprueba que el reinicio recupera el trabajo sin duplicarlo. Verifica permisos por proyecto, Git, terminal y actividad IP saliente sin gastar cuota.

**D-020.1 · Delegación automática.** Los ciclos de equipo del host empiezan en modo manual. Usa `cycle policy propose` para examinar las subtareas en `history ID` y autorizarlas con `cycle continue ID`. Para un encargo automático usa `--delegation auto`. Legion ejecuta en paralelo las ediciones independientes, ordena las que comparten archivo y verifica un único parche antes de la aprobación humana. El presupuesto inicial es de seis llamadas, incluidas planificación y revisión. [Comandos del host y pruebas sin red](piloto/CICLO.md#d-0201).

**D-019.7 · Reintentos acotados.** El equipo conserva el plan confirmado cuando el ejecutor necesita corregir un parche. Si el JSON del plan o de las ediciones es inválido, se puede reintentar dentro de `--attempts`. El ciclo se detiene por cuota, contexto agotado, tiempo de espera agotado, salida truncada o revisión ilegible. [Relevo real](piloto/CICLO.md#d-0197) de OpenCode Go a Qwen4 tras la implementación de Codex y el reinicio del host.

**D-019.6 · Cambio de coordinador antes de revisar.** En un ciclo de equipo con host y sin revisor separado, usa `cycle pause ID` durante la ejecución. Espera al estado `paused` y elige otro miembro compatible con `cycle switch ID --coordinator claude/sonnet --share-diff`. Cada comando requiere una credencial de ejecución nueva. El sustituto revisa una vez el objetivo, el diff verificado y el resumen de pruebas. El plan original queda en local y aplicar sigue requiriendo aprobación humana. [Flujo del host](piloto/IPC.md#d-0196).

**D-019.5 · Relevos por capacidades.** El coordinador revisa por defecto. Si también ejecuta, el resultado se identifica como autorrevisión. Para pedir una revisión a un tercer adaptador del equipo, usa `--reviewer adaptador/modelo --share-diff --attempts 1`. Por ejemplo, con `api` coordinando y `opencode` y `codex` autorizados, elige `--worker opencode --reviewer codex/gpt-6-luna --share-diff`. Elige siempre un modelo disponible en tu cuenta. Para OpenCode conserva el prefijo del proveedor, por ejemplo `opencode/opencode-go/deepseek-v4.1-flash-fast`.

El revisor externo recibe el objetivo, el diff con contexto y el resumen de pruebas. Hay un único intento, sin sustitución automática. Las llamadas pueden consumir cuota. Solo el usuario autoriza la aplicación. [Ejemplo completo](piloto/CICLO.md#d-0195).

Abre **Proveedores** en la app de diagnóstico de macOS o usa `legion providers --installed` para consultar rutas locales y roles. **Leer versiones** o `legion providers --versions` ejecuta cada CLI detectada con `--version`. Añade `--record-versions` a un ciclo para registrar las versiones de los participantes sin rutas. **Buscar novedades** solicita confirmación antes de consultar el registro público de npm. Compara versiones estables, separa las preliminares y nunca instala actualizaciones. Las aplicaciones y extensiones pueden distribuir otras versiones.

### Esfuerzo por proyecto

Elige entre **manual** y **automático**. El modo inicial es manual y respeta los niveles del perfil. Legion conserva ambos ajustes al cambiar de modo. La escala automática inicial es `low,medium,high` para los dos roles. Puedes ajustar cada escala por separado.

```sh
cd ~/Documents/daedalus
./target/release/legion --project piloto effort auto --levels low,medium,high --executor-levels low,low,medium
./target/release/legion --project piloto effort show
./target/release/legion --project piloto effort preview "Migra la base de datos sin perder datos"
```

La vista previa utiliza las mismas reglas que la ejecución, sin abrir agentes ni gastar cuota. En el ejemplo anterior, los tres niveles corresponden a estas tareas.

| Tipo | Ejemplo | Principal | Ejecutor |
|---|---|---|---|
| Simple | Corrige una errata del título | low | low |
| Estándar | Añade un filtro de búsqueda y sus pruebas | medium | low |
| Compleja | Migra la base de datos sin perder datos | high | medium |

Legion comprueba indicios en el texto en español e inglés, como alcance, cambios sensibles y fases de trabajo. Una descripción ambigua recibe el nivel intermedio. Son reglas locales y pueden equivocarse. El selector no inspecciona el repositorio ni envía una petición de clasificación. Solo propone niveles de esfuerzo. Mantiene el agente, el modelo, la participación y los permisos del proyecto.

- `effort manual` reactiva los últimos niveles manuales. Usa `effort manual --effort high --executor-effort medium` para fijar otros o `effort manual --profile` para volver a los del perfil.
- `effort auto` recupera las escalas anteriores. Usa `--same-levels` para que el ejecutor vuelva a compartir la escala principal. Escribe `default` en una posición para omitir el nivel y dejar que la CLI elija. Por ejemplo, `--levels default,default,default --executor-levels low,medium,high` limita el ajuste automático al ejecutor.
- `--effort` y `--executor-effort` en `delegate`, `claude-test`, `chat` o `effort preview` tienen prioridad para esa invocación. En perfiles individuales solo se utiliza el principal. El nivel solicitado puede diferir del efectivo según el proveedor.
- `delegate` y `claude-test` calculan la decisión por encargo y la registran en `history ID`. Si cambian los niveles resueltos, utiliza una clave nueva para una ejecución nueva. No se repiten llamadas por cambiar ajustes.
- En el chat directo de Claude Code, `chat --task "Corrige el título"` envía el mensaje inicial y fija el nivel para esa sesión. Evita secretos en los argumentos de terminal. Sin tarea inicial en automático se mantienen los valores del perfil. Los mensajes posteriores se escriben directamente en la CLI y Legion no los lee.
- La selección se aplica al chat directo de Claude Code, a su prueba nativa y a OpenCode Go → Claude Code mediante `delegate`. Los demás lanzadores directos conservan los ajustes de sus propias CLI.

### Claude Code con uno o dos modelos

Cada carpeta guarda su propia selección. Los ejemplos apuntan a `piloto/` para conservar los ajustes del proyecto principal. Ejecuta los comandos desde la raíz de Daedalus.

**Un solo modelo.** Legion abre Claude Code con el modelo y el esfuerzo elegidos y deshabilita la herramienta Agent en el chat. La prueba automática deshabilita todas las herramientas.

```sh
./target/release/legion --project piloto mode direct claude --model sonnet --effort low
./target/release/legion --project piloto chat
```

**Dos modelos.** Opus coordina y revisa. Sonnet actúa como [subagente nativo](https://code.claude.com/docs/en/sub-agents) llamado `legion-executor`. Ambos usan una misma sesión de Claude Code sin OpenCode. El chat permite que el principal responda directamente a consultas habituales. El reparto es una instrucción al modelo. La prueba automática exige evidencia de la delegación.

```sh
./target/release/legion --project piloto mode direct claude --model opus --effort high --executor sonnet --executor-effort medium
./target/release/legion --project piloto mode show
./target/release/legion --project piloto chat
```

- Usa `--effort` para el modelo único o principal y `--executor-effort` para el ejecutor. Ambos son opcionales. Se admiten `low`, `medium`, `high`, `xhigh` y `max`. Claude Code puede ajustar el nivel según las [capacidades del modelo y las políticas de la cuenta](https://code.claude.com/docs/en/model-config#adjust-effort-level).
- Si eliges un nivel, Legion retira `CLAUDE_CODE_EFFORT_LEVEL` solo del proceso hijo para evitar que imponga el mismo nivel a ambos roles. Al omitir los dos niveles se conservan los ajustes de Claude Code.
- Añade `--participate` al perfil de dos modelos para pedir que el principal también implemente.
- Usa `mode direct claude` sin opciones para volver a la CLI sin personalizaciones de Legion. Cada configuración sustituye la anterior en esa carpeta.

**Prueba real D-001.** Ejecuta el perfil seleccionado sobre una copia temporal de la función del reloj. Se envía a Claude Code el ejemplo incluido, con una propuesta limitada a los argumentos de padStart. Una clave nueva consume cuota. Reutiliza una clave con el mismo perfil para recuperar el registro local. El ID que devuelve el comando permite consultar el historial o el grafo.

```sh
./target/release/legion --project piloto claude-test --key duo-01 --effort high --executor-effort medium
./target/release/legion --project piloto history 2
./target/release/legion --project piloto memory 2
```

Los identificadores corresponden a la instalación de prueba. En una instalación nueva usa los que imprima Legion. [Resultados de los dos ensayos](piloto/CLAUDE.md).

### OpenCode Go delega en Claude Code

```sh
./target/release/legion mode team --coordinator opencode --worker claude
./target/release/legion delegate --pilot --key reloj-go-01
./target/release/legion history 1
./target/release/legion memory 1
```

Sustituye el número por el ID devuelto. Cada clave nueva puede consumir cuota en ambos servicios. Repetir la misma clave para el mismo encargo recupera el registro, incluso si falló. Para cambiar el coordinador dentro de Go usa `--model opencode-go/<modelo>`. El valor inicial es `opencode-go/deepseek-v4.1-flash`. Esta primera ruta admite un encargo a Claude por ejecución. El interruptor de participación del equipo calcula los perfiles elegibles. La ruta actual siempre asigna la ejecución a Claude.

En `delegate`, el parámetro opcional `--effort` selecciona la variante del modelo de OpenCode Go mediante la sintaxis `proveedor/modelo#variante`. Comprueba que esa variante exista para el modelo elegido. `--executor-effort` controla el esfuerzo de Claude Code por encargo. Estos parámetros de equipo se han probado con CLI simuladas.

El piloto envía a OpenCode el objetivo D-001 y transmite a Claude el objetivo, el encargo y la función de ejemplo. Se solicita una expresión con padStart. Solo se admiten parámetros numéricos acotados antes de verificar la propuesta con Node. Legion guarda los eventos y el diff en SQLite. El código original permanece intacto.

Para delegar otro encargo de texto sin adjuntar archivos del proyecto, usa por ejemplo

```sh
./target/release/legion delegate --text "Propón tres casos límite para un cronómetro" --key casos-01
```

Las CLI se inician en directorios temporales con herramientas restringidas. La salida de texto se guarda para revisión y nunca se ejecuta. Evita introducir secretos. Se usan las sesiones locales de cada CLI. OpenCode puede conservar su sesión archivada. Cada proceso tiene un límite de 120 segundos. Para revisar la memoria de texto, usa `memory ID --origin Tarea`.

### Piloto local sin consumo de IA

```sh
./target/release/legion pilot --key estreno
./target/release/legion goal list
./target/release/legion history 1
./target/release/legion memory 1 --origin D-001 --depth 3
```

Sustituye `1` por el identificador que imprima el piloto. Necesitas Git y Node con el ejecutor de pruebas TAP. El piloto utiliza exclusivamente una copia temporal del [ejemplo incluido](piloto/README.md) y un ejecutor determinista llamado Cabra. Reproduce el fallo, propone el cambio, repite ambas pruebas y guarda el diff de Git, el resultado y sus relaciones en SQLite. El original conserva el defecto para poder repetir la prueba. El piloto es independiente del agente seleccionado.

Repetir la misma clave en la misma carpeta recupera el registro sin volver a ejecutar. Si se interrumpió el proceso, puede quedar en `running`. Inspecciona su historial y utiliza otra clave para una ejecución nueva. La aprobación y aplicación se ofrecen en el comando separado `cycle`.

### Memoria de grafos local · D-016

Legion indexa relaciones de las ejecuciones y decisiones explícitas con SQLite FTS5. Busca palabras y recorre relaciones en ambos sentidos, sin iniciar agentes. Cada carpeta de proyecto tiene su propio grafo. Los comandos siguientes guardan dos relaciones de ejemplo y recuperan la segunda a través de la primera.

```sh
./target/release/legion remember Legion persiste_en SQLite
./target/release/legion remember SQLite motivo "Trabajo local sin servidor"
./target/release/legion recall Legion --hops 1
```

- `remember` devuelve el identificador de la relación. Repetir la misma terna devuelve el mismo identificador.
- `recall "consulta"` devuelve JSON compacto con ID, fecha, origen, relación, destino y estado. Una observación conserva el ID de la ejecución y su estado actual. Una propuesta en revisión no demuestra que el cambio esté aplicado. Las propuestas rechazadas se excluyen.
- `--hops 0` limita la búsqueda a coincidencias textuales. Por defecto se admiten dos saltos, doce relaciones y 2048 bytes de JSON. Ajusta `--limit` y `--bytes` para explorar localmente. Una relación que no cabe se omite entera. Un resultado vacío también puede indicar que el presupuesto es insuficiente.
- `forget ID` retira la relación del grafo y del índice. El historial original sigue disponible con `memory ID_DE_EJECUCIÓN`. Para corregir una decisión retira la anterior y guarda la nueva.
- Solo al añadir `--recall "consulta"` a `cycle run` se comparten estos antecedentes con los agentes del ciclo. Puedes previsualizarlos con `recall "consulta"` sin opciones. La selección se realiza de nuevo al iniciar el ciclo. Los recuerdos se tratan como datos históricos. No guardes secretos. El límite de 2048 bytes se aplica al bloque de memoria por envío, no al resto del encargo.

El primer acceso guarda una copia local antes de migrar los esquemas 1 a 10 al esquema 11. Los proyectos ya verificados en el esquema 10 conservan su carpeta. Los catálogos anteriores requieren una confirmación por proyecto. En ciclos fallidos con diagnósticos de Clippy reconocibles, el grafo indexa la ruta relativa Rust y el identificador de la regla. El diagnóstico completo permanece en el historial local. Conserva una copia previa si necesitas usar binarios antiguos. Para probar con datos sintéticos sin tocar tu base, ejecuta `python3 piloto/aceptacion_d016.py` desde la raíz tras compilar en modo release. El ensayo usa dos proyectos temporales y mide siete consultas por término, incluido el arranque de la CLI.

### Memoria portable y copias cifradas · D-015

Usa `./target/release/legion backup preview` para revisar qué se incluirá. Por defecto se copia la memoria del proyecto, su configuración y las conversaciones locales, incluidos borradores e hilos archivados. Añade `--code` para incluir el historial de Git y los cambios rastreados. Necesitas Git y Gitleaks en el PATH.

La [guía de recuperación](piloto/PORTABILIDAD.md) explica cómo generar la clave, guardar un paquete cifrado, programar copias y ensayar la restauración en otra carpeta. **Guarda la clave por separado. Sin ella no podrás abrir el paquete.** La base activa y su copia previa a la migración permanecen en texto legible.

### Objetivos y datos locales

```sh
./target/release/legion goal add "Revisar el formato de duración" --key reloj
./target/release/legion goal list
```

Usa `goal pause ID`, `goal resume ID` y `goal cancel ID` para administrar objetivos manuales en local. Usa `/goal` para trabajar de forma autónoma con el host.

Legion conserva un UUID portable y comprueba la identidad local de la carpeta por separado. Si cambia o requiere confirmación, cierra el host y ejecuta `legion backup links`. Usa `legion --project RUTA backup bind UUID` para confirmar que sigue siendo el mismo proyecto, `backup move UUID` con la nueva ruta para localizar el original o `backup separate UUID` para empezar otro proyecto en la ruta anterior y conservar el historial previo por separado.

El historial y los parches se guardan en texto legible. Evita secretos en los objetivos. Puedes elegir otro fichero con `--db /ruta/legion.sqlite3`.

| Sistema | Archivo predeterminado |
|---|---|
| macOS | `~/Library/Application Support/Daedalus/legion.sqlite3` |
| Windows (previsto) | `%LOCALAPPDATA%\Daedalus\legion.sqlite3` |
| Linux (sin validar) | `$XDG_DATA_HOME/Daedalus/legion.sqlite3` o `~/.local/share/Daedalus/legion.sqlite3` |

### Desarrollo

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
cargo test --workspace --locked -- --include-ignored --test-threads=1
```

Los contratos de la CLI usan los dos binarios de depuración. El último comando incluye el piloto con Node y Git y las pruebas de aislamiento de macOS con Python 3, sin llamadas a modelos. Para probar únicamente el código Rust y los lanzadores simulados omite `-- --include-ignored --test-threads=1`.

## Probar el diseño

1. Abre la [maqueta](Mapa.html), escribe `/` en el chat y filtra por `goal`. Prueba `/goal Corregir el reloj y verificar el formato 01:05`. Puedes pausar y reanudar el objetivo de ejemplo.
2. Pulsa **src → duracion.mjs** en Reloj. Cambia una línea y selecciona la pestaña **Brújula**. Cuando vuelvas a Reloj, la edición seguirá allí.
3. Guarda con ⌘S o Ctrl+S, vuelve al chat y abre **Git**. Guardar modifica la copia de ejemplo en memoria. Recargar la página restablece los datos y descarta las ediciones de la simulación.

## Cuatro principios

1. **Los modelos son reemplazables.** Cambiar de modelo o de coordinador conserva el hilo del proyecto, el trabajo pendiente y las pruebas ya realizadas.
2. **El conocimiento pertenece al usuario.** La memoria se guarda localmente por proyecto. El usuario decide qué corregir, exportar, eliminar y compartir.
3. **La infraestructura es independiente del proveedor.** Legion controla las tareas, Git, la memoria, los permisos y Computer Use. Cada proveedor se conecta mediante un adaptador.
4. **La ubicación del motor es independiente de la interfaz.** El escritorio funciona sin servidor. [Legion Server](PLAN.md#legion-server--homelab-opcional-tras-la-primera-alpha-local) es una opción futura para desarrolladores con un nodo propio 24/7. No se requiere Docker ni K3s.

## Cero telemetría

Daedalus y Legion no enviarán estadísticas de uso, identificadores de instalación ni informes automáticos de errores. El historial y los contadores de consumo se gestionan localmente. Los agentes externos que elijas reciben los datos necesarios para sus tareas y tienen sus propias políticas de privacidad.

Si encuentras un fallo, puedes [abrir una incidencia en GitHub](https://github.com/antoniocab/Daedalus/issues/new). Basta con indicar la versión, el sistema operativo, los pasos para reproducirlo y qué esperabas que ocurriera. El repositorio es público. Omite claves, datos personales y código privado.

## Tu equipo, tus reglas · Diseño previsto

Codex, Claude Code y OpenCode ya pueden coordinar y revisar ciclos de equipo desde sus CLI. Si la herramienta tiene una sesión compatible, Legion no requiere una clave de API adicional. La conexión, el acceso y la cuota dependen del proveedor. El adaptador `api` es opcional. Consulta `legion providers --role cycle_coordinator` y `legion mode plan` sin invocar modelos.

- **Solo coordinar.** El coordinador reparte la tarea y recoge los resultados de los demás.
- **Coordinar y participar.** También puede encargarse de implementar, comprobar o revisar una parte del trabajo si dispone de las capacidades necesarias.

Puedes guardar la elección por proyecto o cambiarla para un solo encargo. Con OpenCode y Claude Code basta para ensayar el reparto en ambas direcciones. Puedes sustituir OpenCode por cualquier conexión que cumpla el contrato.

## La prueba de la cabra 🐐

> Si la cabra te sirve un LLM, bienvenida al equipo.

En la [maqueta interactiva](Mapa.html), pulsa **OpenCode Go** y elige **Cabra 🐐**. Activa **Permitir que el coordinador también trabaje** y compara el reparto. La cabra puede dirigir la reunión y luego ponerse a picar código. El grafo conserva las decisiones aunque la cabra se vaya al monte. Es una simulación local, sin credenciales ni llamadas a modelos.

### API compatible con Ollama local

El adaptador `api` usa [Chat Completions](https://docs.ollama.com/api/openai-compatibility) para el chat persistente y los ciclos fijos. Entrega un mensaje final por petición. Para repartir tareas, proponer cambios o revisar un parche, el modelo debe respetar el contrato JSON. Legion ejecuta las comprobaciones y espera tu aprobación. El adaptador carece de acceso a herramientas y terminal.

Configura estas variables en la CLI o antes de arrancar el host. Sustituye `<UUID>` por el identificador del hilo. El ajuste de parada es específico de esta versión de Inkling, que devolvía texto vacío con los valores originales. Omítelo con otros modelos.

```sh
export LEGION_API_BASE_URL=http://127.0.0.1:11434/v1
unset LEGION_API_KEY_FILE LEGION_API_STOP
export LEGION_LOCAL_TIMEOUT_SECS=600
export LEGION_API_MAX_TOKENS=4096
export LEGION_API_REPORT_USAGE=1
export LEGION_API_STOP='<|content_model_end_sampling|>'
MODEL='hf.co/unsloth/Inkling-2-Mini-GGUF:UD-Q2_K_XL'
./target/release/legion providers api --check
./target/release/legion thread new "Ollama"
./target/release/legion thread send "<UUID>" "6 + 7?" --provider api --model "$MODEL"
```

Para reutilizar la conexión, ejecuta `legion mode team --coordinator api --participate` y añade `--coordinator-model "$MODEL" --worker api --worker-model "$MODEL" --attempts 1` al [ciclo](piloto/CICLO.md). Planificación, edición y revisión son peticiones distintas con la misma cuenta. Para separar la ejecución, omite la participación y elige otro ejecutor.

En una prueba local con Inkling 2 Mini UD-Q2_K_XL, una conexión cubrió los tres roles. Legion verificó una corrección de una línea de Rust en una copia temporal y conservó el original. Al repetir la tarea con la misma clave de idempotencia recuperó la propuesta.

Incluye la versión en la URL base. Legion añade `/chat/completions`. HTTP solo se admite en la máquina local. Para HTTPS remoto puedes indicar en `LEGION_API_KEY_FILE` la ruta absoluta a un archivo externo al repositorio (permisos 600 en Unix) con la clave Bearer. Legion no busca claves automáticamente. La comprobación pasiva solo valida la configuración. Las llamadas remotas tienen un límite de 180 segundos.

**Presupuesto de salida.** Usa `LEGION_API_MAX_TOKENS` para solicitar entre 1 y 131072 tokens de salida por petición (2048 por defecto). El valor se aplica al chat y a todos los roles de ciclos fijos mediante Chat Completions. El servidor puede imponer un límite menor. El prompt también ocupa espacio en la ventana de contexto. Con `LEGION_API_REPORT_USAGE=1`, la CLI sin host imprime por stderr los conteos de entrada y salida que devuelve el proveedor.

**Recursos locales.** En conexiones de bucle local, `LEGION_LOCAL_TIMEOUT_SECS` fija el tiempo por petición (1–3600 segundos, 600 por defecto). El host limita cada proceso a una hora y también aplica el saldo de tiempo activo del ciclo. Legion admite un turno o ciclo de API local por usuario entre todos sus procesos. Si hay otro activo, rechaza la petición de inmediato. Las demás aplicaciones y las API remotas funcionan de forma independiente.

Para Ollama en el puerto 11434 con ruta `/v1`, Legion [solicita liberar el modelo](https://docs.ollama.com/faq#how-do-i-keep-a-model-loaded-in-memory-or-make-it-unload-immediately) al terminar el turno o ciclo, incluso si falla, y antes de cambiar de modelo. Usa `LEGION_OLLAMA_UNLOAD=0` para mantenerlo en memoria o `1` para otro puerto local de Ollama. Esto afecta al modelo compartido con otros clientes. Si el proceso termina por la fuerza o el servidor deja de responder, la liberación puede fallar. Compruébala con `ollama ps`.

### D-013 · ¿Puede un solo modelo corregir la paginación?

Legion asignó tres tareas al mismo modelo en una [copia histórica del piloto de Rust](https://github.com/antoniocab/Daedalus/tree/df3eb4a/piloto/d013). El modelo planificó la solución, modificó dos archivos y revisó el diff verificado. Las tres pruebas fallaban al inicio y eran de solo lectura.

| Modelo y conexión | Resultado |
| --- | --- |
| Qwen4-35B-A3B mediante Ollama en Proxmox | Con memoria del grafo, el segundo intento superó las tres pruebas y las cuatro comprobaciones, incluido Clippy. El ciclo tardó 235 segundos y quedó pendiente de aprobación humana. |
| Inkling 2 Mini Q2 mediante Ollama local | Clippy rechazó el primer parche. El segundo intento se interrumpió. |
| Haiku 5.5 mediante OpenCode Go | Superó las pruebas al primer intento en 20 segundos con una compilación experimental de la CLI que habilitaba OpenCode como ejecutor. |

El primer ciclo de Qwen sin memoria terminó con el aviso `clippy::manual_is_multiple_of`. En el siguiente, `--recall paginas` recuperó ese diagnóstico. El plan lo citó, la primera propuesta falló la validación JSON y el reintento usó `div_ceil`. Las cinco peticiones sumaron 6073 tokens de salida. La mayor usó 1869 de los 4096 permitidos por petición. Estos ensayos aislados no permiten atribuir el resultado a la memoria ni al aumento del límite.

Legion se ejecutó en el Mac y accedió a Ollama por un túnel SSH temporal. Para reproducir la conexión, apunta `LEGION_API_BASE_URL` al puerto local del túnel con el sufijo `/v1`, configura `LEGION_OLLAMA_UNLOAD=1`, elimina `LEGION_API_STOP` del entorno y usa el identificador exacto del modelo del servidor. [Procedimiento del piloto](piloto/CICLO.md#d-013).

## Qué recordará Legion

Si preguntas «¿Por qué cambiamos el formato del reloj?», el grafo enlazará la decisión con el fallo de los 65 segundos, el archivo afectado, la corrección y las pruebas. Podrás abrir las fuentes y ver para qué revisión se verificó el resultado. Si cambias de proveedor, Legion podrá reconstruir el contexto pertinente a partir de esos registros.

## Estado del proyecto

El [núcleo de Legion](crates/legion/src/lib.rs) y su [CLI](crates/legion-cli/src/main.rs) funcionan en macOS Apple Silicon. Ya se pueden probar los ciclos con aprobación, Project Discovery, la memoria de grafos y las copias cifradas. Windows y Linux quedan por verificar.

### Legion Host en macOS · D-017.2

La CLI puede trabajar con la misma base que un host activo. Para gestionar objetivos, consultar el historial, buscar o editar recuerdos y configurar agentes y esfuerzo, negocia permisos por un socket Unix privado. El host guarda cada cambio de estado del objetivo y su evento en una sola transacción SQLite.

Sin un host activo, la CLI puede abrir la base con un bloqueo compartido. Si el host tiene el bloqueo exclusivo, las operaciones aún pendientes de migración, como `backup list`, devuelven `profile_busy`. Para un perfil personalizado, usa `--host-profile RUTA` y añade `--db ARCHIVO` si elegiste una base distinta de la predeterminada del perfil. Esta opción exige que el host esté activo.

Tras [compilar los binarios de depuración](#desarrollo), ejecuta el bloque completo desde la raíz. Crea un perfil temporal y un objetivo sin invocar modelos. El auxiliar se cierra tras un breve periodo de inactividad.

```sh
profile=$(mktemp -d /tmp/legion.XXXXXXXX) &&
  ./target/debug/legion ipc --profile "$profile" &&
  ./target/debug/legion --host-profile "$profile" goal add "Demo" --key demo &&
  ./target/debug/legion --host-profile "$profile" goal list
```

**Ciclos de agentes.** El host activo exige una [credencial de sesión de un solo uso](piloto/IPC.md#ciclos-de-proyecto) para iniciar o cancelar un encargo, aprobar una propuesta o aplicar un parche. No relanza ciclos interrumpidos automáticamente. Si el resultado de un parche es incierto, revisa los archivos y ejecuta [`cycle reconcile ID`](piloto/IPC.md#reconciliacion) sobre el intento bloqueado. La confirmación conserva los archivos y requiere permiso de aplicación cuando el host está activo. Consulta la [hoja de ruta](PLAN.md#d-0172--operaciones-de-proyecto-en-legion-host).

### Conversaciones locales · D-018

Con un perfil activo, usa `legion --host-profile RUTA thread new "Prueba"`. Sustituye ID por el UUID devuelto, sin comillas, y conserva el mismo perfil y proyecto para cada comando.

- `thread draft ID "Hola"` guarda un borrador. `thread send ID` inicia un ensayo local con Cabra y devuelve la clave de petición. Usa `thread stop ID --key UUID` para cancelar ese turno.
- `thread resume ID --after 0 --limit 100` lee una página. Continúa desde la última secuencia recibida hasta alcanzar `last_seq`. El envío al host es asíncrono.
- `thread watch ID --after 0` sigue el turno activo e imprime un evento JSON por línea. Para reconectar, sustituye 0 por el último `seq` procesado. Cerrar el lector deja que Cabra continúe. Al alcanzar el final de un hilo inactivo, el lector termina. [Ensayo de desconexión](piloto/IPC.md#streaming-de-chat-local).
- `thread fork ID "Rama"` copia el historial. `thread archive ID` oculta el hilo, `thread list --archived` lo encuentra y `thread archive ID --undo` lo reactiva.

Cabra sigue siendo el valor local predeterminado. Con o sin host, `--history` incluye hasta 16 KiB de contexto reciente y conserva los intercambios completos. Las [pruebas de aceptación](tests/contracts/acceptance.rs) recuperan los hilos desde una copia cifrada y comprueban el aislamiento entre proyectos. Para usar Claude Code, OpenCode o Codex en el host, consulta [permisos y ejemplos](piloto/IPC.md#turnos-con-proveedores-externos). Cada turno externo consume un permiso de un uso y puede gastar cuota. Elige el modelo y, si procede, el esfuerzo. En la CLI, `--history` añade intercambios anteriores, incluso de otro proveedor del hilo. En el chat con host, los adjuntos se quedan en local por defecto. Revisa el texto completo con `--share-files --preview` y envía el mismo turno con `--share-files --confirm-context HUELLA` y un permiso nuevo de chat. El grafo con `thread send --recall` requiere la CLI en frío. `thread` gestiona hilos de Legion y `chat` abre la CLI del proveedor. Los contratos se han probado con simuladores.

### Diagnóstico con AppKit

La [ventana de diagnóstico](piloto/IPC.md) incluye su propio auxiliar. Permite comprobar la conexión y reanudar eventos de prueba. Los permisos de diagnóstico no autorizan la aplicación de parches.

Desde la raíz, con Rust y las herramientas de desarrollo de Apple instaladas, puedes compilar la ventana y comparar el PID que muestra con el de la CLI.

```sh
sh apps/macos/Diagnostic/build.sh
open target/DaedalusDiagnostic.app
./target/release/legion ipc
./target/release/legion ipc --check-stream
```

- [Plan de desarrollo](PLAN.md) · Arquitectura, memoria, adaptadores y criterios de entrega.
- [Computer Use](COMPUTER_USE.md) · Permisos, pruebas visuales y ajustes reversibles.
- [Piloto](piloto/README.md) · Fallo reproducible, memoria entre sesiones y cambio de proveedor.
- [Maqueta de escritorio unificada](Mapa.html#demo) · macOS, Windows y Linux.

## Protección de secretos con Gitleaks

En cada clon, instala [Gitleaks](https://github.com/gitleaks/gitleaks) y activa los controles locales desde la raíz del repositorio. En macOS puedes instalarlo con `brew install gitleaks`.

```sh
git config --local core.hooksPath .githooks
gitleaks git --redact --no-banner --log-opts="--all" .
```

Antes de crear un commit se revisan los cambios preparados. Antes de publicar se revisan los commits que se van a enviar, incluido el historial de las ramas nuevas. Si el análisis falla o detecta un secreto, Git detiene la operación. Retira el secreto de todos los commits afectados antes de volver a intentarlo. Si ya se compartió, revócalo o rótalo.
