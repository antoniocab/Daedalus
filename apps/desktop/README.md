# Daedalus · M3.9.1

Primera ventana de desarrollo para macOS arm64. La vista común se compila con React, TypeScript y esbuild. AppKit presenta la ventana, los menús y el selector de carpetas. WKWebView carga los recursos del paquete desde disco. El puente de [macOS](../macos/Daedalus/Bridge.swift) solo admite acciones concretas sobre proyectos abiertos desde el selector. Legion mantiene el catálogo en un proceso local independiente.

## Compilar y abrir

Desde la raíz, con Node, npm, Rust, las herramientas de Apple y las dependencias de Cargo en caché, ejecuta lo siguiente.

```sh
npm ci --prefix apps/desktop --ignore-scripts --no-audit --no-fund
sh apps/macos/Daedalus/build.sh
open target/Daedalus.app
```

La firma es local. Cierra la aplicación antes de recompilar. El perfil de escritorio se guarda en `~/Library/Application Support/Daedalus/desktop`. Está separado del perfil habitual de la CLI. Elige la misma carpeta para recuperar sus conversaciones en ese perfil. Al reiniciar, la app restaura las pestañas en orden, el proyecto activo y el hilo elegido. El fichero privado `tabs.json` contiene rutas canónicas e identificadores. Los borradores siguen en Legion. Si falta un proyecto o cambia de identidad, se omite con aviso. Cerrar una pestaña la retira del próximo inicio.

- **⌘O** abre una carpeta. El botón + añade otra pestaña. **⌘N** crea un chat en el proyecto activo.
- **Intro** envía y **Mayús Intro** inserta un salto. Cabra repite el mensaje para ensayar el flujo sin gastar cuota. La vista recupera hasta 500 eventos recientes por hilo al abrirlo.
- Los proveedores externos requieren su CLI o API configurada y el identificador de modelo. Con **Enter** o **Enviar** se comparte solo el mensaje con el modelo visible. **Mayús+Enter** añade una línea. En **Contexto** puedes activar la confirmación de todos los envíos externos del proyecto.
- Si otra sesión modifica tu borrador, pulsa **Comparar borradores**. Puedes editar tu texto antes de elegir entre reemplazar la versión guardada o cargarla descartando la tuya. El guardado automático y el envío quedan en pausa hasta resolverlo. Si vuelve a cambiar la revisión, compara otra vez.
- **Contexto** permite elegir hasta 20 turnos completos del hilo. Legion los ordena cronológicamente y comprueba que caben en 16 KiB de contexto. La búsqueda se limita a los últimos 512 eventos y 64 KiB de registros, hasta el último borrado o compactación. Si un turno queda fuera, se rechaza la selección completa. La confirmación nativa muestra el contenido exacto que prepara Legion. Cancelar conserva el borrador. El historial empieza vacío y la selección se borra al enviar, cambiar de modelo o hilo y reiniciar. Para los adjuntos, escribe una ruta relativa por línea (hasta ocho archivos de texto de 8 KiB cada uno). Pulsa **Revisar adjuntos** para recuperar las rutas de un borrador de la CLI. Para consultar el grafo, escribe una búsqueda de hasta 256 bytes. Se revisan hasta cinco coincidencias directas del proyecto (4 KiB). El mensaje completo con contexto admite 32 KiB. La autorización se limita al contenido revisado y al destino de ese envío. Al abrir desde Finder, Daedalus conserva las rutas absolutas del PATH y añade las ubicaciones habituales de Homebrew, Cargo, OpenCode, npm, Bun y `~/.local/bin` para el host y la terminal integrada. Si tu CLI depende de una ruta personalizada, inicia Daedalus desde una terminal que ya la tenga configurada.

## Conversaciones y memoria

- Abre **… → Archivar** para retirar el hilo de recientes. Pulsa el encabezado **Conversaciones** para ver **Archivadas**. Puedes leer el chat y el borrador y usar **… → Restaurar** para continuar. Los adjuntos siguen apuntando a los archivos del proyecto.
- Abre **Memoria del proyecto** con el botón del cerebro. Desde un hilo activo, **Añadir decisión** vincula un tema, una relación y una decisión breve con su justificación. Escribe solo información que quieras conservar por separado. Una decisión idéntica en dos hilos comparte el mismo registro. Las conversaciones antiguas no se analizan automáticamente.
- Las sugerencias pendientes se omiten en la búsqueda del modelo. **Fijar** prioriza un recuerdo entre las coincidencias. **Excluir del próximo envío** lo deja fuera de la recuperación hasta que Legion acepte el siguiente mensaje externo del proyecto. Puedes deshacer la exclusión. Las correcciones afectan al registro compartido. **Eliminar** lo retira del grafo de todo el proyecto. Las evidencias originales de objetivos permanecen independientes.
- **… → Borrar** muestra el título y el identificador del hilo. Detén cualquier respuesta activa o vuelve al hilo para gestionar el objetivo. Después de detener una respuesta, espera al cierre y revisa de nuevo. En **Conservar en el grafo** se marcan las decisiones confirmadas. Marcar una sugerencia la confirma. Los recuerdos compartidos y las evidencias independientes conservan sus fuentes. Cancelar el borrado conserva el hilo.
- Al confirmar, Legion borra del perfil local los eventos del hilo, el borrador, las referencias a adjuntos y los recuerdos exclusivos sin marcar, incluidas sus entradas de búsqueda. Las rutas se guardan en SQLite y los archivos originales pertenecen al proyecto. La transacción se confirma completa o se revierte. No se envía el chat a ningún modelo para resumirlo.

El borrado es lógico y local. No garantiza el borrado físico de páginas SQLite, ni modifica otras conversaciones, copias anteriores, objetivos, commits o registros del proveedor. Restaurar una copia anterior puede recuperar un hilo borrado. El esquema 12 guarda las fuentes de las decisiones en las nuevas exportaciones. Antes de migrar una base anterior, Legion crea una copia privada `.pre-v…sqlite3` junto a la base. Usa la versión nueva del motor con el perfil migrado.

## Editar un archivo

Pulsa un archivo de texto en **Archivos**. Daedalus abre un editor de CodeMirror 6 por proyecto con numeración de líneas, resaltado de sintaxis, búsqueda (⌘F), deshacer y rehacer. **Anterior** y **Siguiente** permiten desplazarse por documentos largos dentro de la misma edición. Se admiten hasta 128 KiB de texto UTF-8, incluido el marcador inicial si lo hay.

- **⌘S** guarda mediante Legion y actualiza el estado de Git. La vista de diferencias permanece en modo de lectura. Guardar no prepara cambios ni envía el documento al chat.
- **Esc** o **Volver al chat** recuperan la conversación. **⌘W** cierra primero el editor y, si ya está cerrado, el proyecto. El punto naranja identifica una pestaña con cambios pendientes. Cambiar de proyecto conserva la edición en memoria. Guarda antes de reiniciar.
- Si hay cambios pendientes, puedes guardar, descartar o cancelar al cerrar o sustituir el documento. Si otra aplicación cambia el contenido en disco, Legion rechaza el guardado y mantiene tu edición. Copia los cambios que quieras conservar, pulsa **Recargar desde disco** y descarta la copia local solo cuando estés listo para combinar los cambios.
- Con clic derecho o **…** puedes **Abrir externamente** con la aplicación predeterminada, elegir **Abrir con…** o **Mostrar en Finder**. Las aplicaciones externas leen la versión en disco. Legion restringe la apertura de ejecutables, enlaces y formatos no admitidos. Finder también permite revelar carpetas.

## Recuperación y actividad entre proyectos

- Al cerrar una pestaña o salir, Daedalus avisa si ha detectado una respuesta o un objetivo pendiente. Cerrar la vista no equivale a cancelar el trabajo. Durante una operación de escritura Git, espera a que termine.
- Un canal local de chat separado atiende borradores, lectura de eventos y cancelación mientras el controlador espera una operación larga. Las autorizaciones, las terminales y las operaciones de Git siguen pasando por el controlador. Si el canal adicional no está disponible se usa el principal.
- El explorador pide hasta 64 entradas por página. Pulsa **Mostrar más archivos** para continuar. Git reúne las páginas de una misma consulta antes de liberar su permiso.
- Las preferencias auxiliares de pestañas, modelos y autorizaciones de cuota se guardan en archivos privados. Si se detecta JSON ilegible, Daedalus conserva el original con sufijo `.corrupt-<UUID>` en el perfil y usa los valores predeterminados. Vuelve a abrir las carpetas que falten y revisa los permisos de cuota. La base de Legion y el perfil de Reloj tienen recuperación independiente.
- Si Reloj pierde el foco, se interrumpe la prueba. Recuperar la ventana no reanuda la entrada. Si su perfil resulta ilegible, se conserva y el chat sigue disponible.

## Git

Puedes abrir cada worktree creado con `git worktree add` como un proyecto independiente. Git y Terminal toman la rama de esa carpeta. Cada worktree tiene su propio índice y bloqueos, aunque comparta historial y referencias. Legion comprueba que los metadatos apunten de vuelta a la carpeta abierta. Las redirecciones arbitrarias de `.git` quedan fuera de este flujo.

1. En **Git**, pulsa un archivo para ver las diferencias. **+** prepara la versión en disco y **−** retira del índice sin descartar los cambios locales. Un archivo puede aparecer en ambos grupos si se ha vuelto a modificar. Guarda el editor antes de preparar ese archivo.
2. Escribe el mensaje y pulsa **Commit**. Revisa la rama, el mensaje y la lista completa de archivos preparados en el diálogo de macOS. El commit es local. Cancelar mantiene el mensaje.
3. **Publicar** envía el historial de la rama actual hasta el commit indicado a la misma rama de `origin`. Comprueba la URL y el hash antes de confirmar. Requiere un único destino compatible configurado en Git y credenciales que funcionen sin una terminal interactiva. No se fuerza la publicación.

En **Git → Cambios**, pulsa la flecha de retorno junto a **+** para **Descartar cambios**. Revisa la ruta y el diff completo. Las líneas con **−** pertenecen al índice y las de **+** al archivo en disco. Cancelar deja el archivo intacto. Confirmar reemplaza el contenido en disco por la versión del índice, incluida cualquier parte que ya hayas preparado. Git no puede recuperar por sí solo las ediciones descartadas.

El descarte admite archivos de texto UTF-8 bajo seguimiento de hasta 128 KiB por versión. Conserva los permisos del archivo. Quedan fuera los archivos nuevos, eliminados, renombrados, binarios, enlaces y conflictos. Si hay ediciones sin guardar, resuélvelas en el editor. Si cambian el índice o el archivo durante la revisión, actualiza Git y revisa otra vez.

Legion valida otra vez la revisión antes de ejecutar cada acción con un permiso de un uso. Si el repositorio cambia, actualiza el estado y vuelve a revisar. Si se pierde la conexión durante la operación, comprueba el historial y el remoto antes de repetir. La aplicación respeta la identidad, la firma y los hooks de Git. Utiliza repositorios de confianza.

## Terminal

Pulsa el icono de terminal junto a las pestañas o **Ctrl + acento grave**. Elige un intérprete registrado en macOS y confirma la carpeta inicial. Trabaja únicamente en proyectos de confianza. La shell usa los permisos de tu cuenta y puede salir de esa carpeta. La cabecera indica la ruta y la rama de inicio, que pueden cambiar al ejecutar comandos.

- Arrastra el borde superior para cambiar el tamaño. **Ctrl+C** interrumpe el trabajo en primer plano. **Procesos** muestra los PID de la sesión y permite detener un grupo con confirmación.
- Ocultar el panel o cambiar de proyecto conserva la sesión. Puedes mantener una terminal por proyecto y hasta ocho en el controlador. El texto y los comandos del chat no se ejecutan automáticamente.
- La papelera cierra la sesión. Cerrar la pestaña, desconectar el controlador o salir de la app también la termina. Las terminales no se restauran al reiniciar. La shell puede guardar su propio historial.

## Equipo y proveedores

Abre el selector del compositor con el botón del modelo. **Listo**, Escape o el mismo botón lo pliegan sin perder el borrador. Las elecciones se mantienen al alternar modos mientras el hilo está abierto. **Restablecer** recupera los valores del proyecto.

- **Directo** (`/model`) elige el modelo y el esfuerzo del mensaje. **Ensayo local** usa Cabra. Si un nombre tiene varias conexiones, comprueba el destino antes de enviar.
- **Equipo** (`/agents`) elige por separado los modelos que coordinan, ejecutan y revisan. Puedes repetir un modelo con esfuerzos distintos. Enviar abre el formulario de `/goal`. Puedes rotar el coordinador entre miembros compatibles sin dar permiso de ejecución a quien carecía de él.
- **Auto** usa la clasificación local del mensaje o tarea. **Predeterminado** omite el parámetro. El catálogo se construye con los modelos configurados y las capacidades declaradas por Legion. No consulta catálogos externos ni comprueba en vivo qué variantes admite una suscripción. Una conexión sin niveles declarados muestra esfuerzo fijo.

Abre **Equipo** en la cabecera del chat. Cada pestaña de proyecto conserva sus ajustes. Guarda o restablece los cambios antes de pasar a otra sección.

- **Equipo del proyecto**. En modo equipo elige quién coordina y revisa, marca los ejecutores y decide si el coordinador también puede ejecutar. Si hay varios, puedes elegir uno predeterminado o decidir en cada objetivo. El modo directo configura el lanzador de Legion. Claude Code admite modelo principal y ejecutor nativo opcional. Para usar `/goal` necesitas el modo equipo.
- **Proveedores** (`/providers`). Consulta las capacidades y la detección local. «CLI detectada» indica que el host encontró el ejecutable. No verifica sesión, modelo ni cuota. Configura la autenticación fuera de Daedalus. Introduce solo identificadores de modelo, nunca credenciales. Para OpenCode usa el prefijo `opencode/` u `opencode-go/`. Introduce varios identificadores separados por comas, con el predeterminado primero. Los valores opcionales se guardan en `models-<UUID>.json` en el perfil privado de este Mac y se proponen al elegir un modelo en el chat o en un nuevo objetivo. Puedes sustituirlos para el encargo actual.
- **Esfuerzo** (`/effort`). Configura niveles manuales o asigna niveles a tareas simples, estándar y complejas. El ejecutor puede tener su propia escala. Depende de la compatibilidad del modelo. El chat conserva su selector independiente.

## Cuotas y ventanas de uso

Escribe `/usage` o abre **Equipo → Cuotas**. El panel relaciona los modelos registrados o configurados con su proveedor y los alias de la cuenta. El panel lee la caché de Legion. **Leer caché** vuelve a consultar el host local. **Actualizar** pide confirmación para consultar la fuente seleccionada una vez. Los turnos locales no miden tokens, facturación ni consumo de la cuenta.

1. En **Instancias del proyecto**, registra un alias para la sesión predeterminada. Varios alias del mismo perfil comparten saldo. Quitar un alias no cierra sesión. Para OpenCode Go indica el modelo exacto de `/goal`, con prefijo `opencode-go/`.
2. Codex consulta la sesión activa de su App Server. OpenCode Go necesita `LEGION_GO_KEY_FILE` y Claude Code lee `LEGION_CLAUDE_USAGE_FILE`. Define esas variables en el entorno que inicia Legion y consulta [cómo preparar los archivos privados](../../piloto/CUOTAS.md#usage). No introduzcas credenciales en Daedalus. Actualiza la lectura si cambias de cuenta.
3. Revisa cada ventana por separado. Los plazos dependen del proveedor. El panel muestra la fecha local y el tiempo restante si se conocen. Los datos caducan al llegar a cinco minutos, ante un reinicio de ventana o una actualización fallida. Ninguna ventana se rellena artificialmente al llegar a cero.
4. Si necesitas pausas automáticas, pulsa **Autorizar al iniciar Legion**. El perfil privado guarda la ruta y la identidad de la carpeta en `quota-roots.json`. La autorización y su retirada se aplican al arrancar un nuevo host. Sal de la app y vuelve a abrirla. Si el host sigue trabajando en segundo plano, pausa o cancela los objetivos que no deban continuar y comprueba el estado del planificador.
5. En `/goal` elige **Manual** (predeterminado), **Equilibrada** (reserva del 10 %), **Ahorro** (25 %) o **Nocturna** (22–06 UTC, reserva del 10 %). La prioridad alta respeta la reserva. El consumo por intento es una estimación, no un tope de facturación. Cada rol necesita una instancia compatible. La API genérica no admite estas políticas. La gestión automática puede consultar saldos y reanudar objetivos aunque la ventana esté cerrada. La aprobación y la aplicación siguen siendo manuales.

## Comandos y objetivos

Escribe `/` en el chat y filtra por nombre o descripción. Usa las flechas, Tab para completar, Enter para enviar y Escape para cerrar el menú. `/help` muestra el catálogo. Daedalus interpreta los comandos localmente. Algunos, como `/computer` con texto adicional, consultan al modelo. Para comentar una ruta absoluta, escribe texto antes de la ruta.

- `/new`, `/resume`, `/clear` y `/stop` crean un chat, enfocan el historial, limpian la vista o detienen la respuesta. `/model` abre Directo y `/status` muestra el proyecto, la rama, la selección y el estado del chat.
- `/computer` comprueba la presencia de Reloj en macOS. Con texto adicional, por ejemplo `/computer comprobar Reloj`, consulta al modelo directo y puede consumir cuota.
- `/clock-format` prueba 24 horas y recupera el formato de 12 horas en el Reloj de ensayo. Si lo interrumpes, usa `/clock-format restore` para revisar la restauración pendiente. Añade `12` o `24` en lugar de `restore` para guardar una elección en este proyecto. [Ajustes reversibles](../../COMPUTER_USE.md#m44--ajustes-reversibles-de-reloj-en-macos)
- `/clock` solicita una prueba local de interacción. Permite poner en primer plano las dos ventanas de Reloj, escribir 65 y pulsar Convertir en cada una. La tarjeta debe mostrar `01:5` y luego `01:05`. Puedes pausar y detener desde la ventana de Reloj. Cambiar de aplicación interrumpe el ensayo. El perfil Automático solo cubre la observación. [Alcance de la prueba](../../COMPUTER_USE.md#m43--probar-la-conversión-en-macos)
- `/git` y `/diff` abren Git para seleccionar un cambio. `/commit` enfoca el mensaje sin crear el commit. `/terminal` muestra el panel del proyecto.
- Escribe, por ejemplo, `/goal Corrige el cálculo del total y comprueba los tests`. Indica los archivos editables con una ruta relativa por línea y verifica los tres roles en el selector. Puedes editar el objetivo antes de iniciarlo. El formulario es temporal hasta que Legion acepta el encargo.
- En **Verificación**, elige **Automática** para detectar las pruebas, **Manual** para usar `.daedalus/legion.json` o **Asistida** para que el coordinador elija comprobaciones adicionales durante el reparto sin otra llamada. Consulta [dependencias y límites](../../piloto/DISCOVERY.md).
- Escribe `src/lib.rs` para editar una fuente, `test:tests/value.rs` para editar una prueba existente o `+tests/extra.rs` para crear un archivo en una carpeta existente. Cada permiso corresponde a una ruta exacta. La propuesta incluye los archivos nuevos y requiere revisión, aprobación y aplicación separadas. Comprueba especialmente que los cambios en pruebas conservan las garantías originales.
- Se necesita modo equipo. Si el proyecto carece de configuración, la confirmación guarda el equipo antes de iniciar el ciclo. Un rechazo posterior del motor puede dejar ese equipo guardado. Para cambiar el equipo guardado o salir del modo directo del proyecto usa **Equipo del proyecto**. El proveedor del chat se elige por separado.
- Confirma solo en proyectos de confianza. El ciclo puede compartir código y cambios con los proveedores y ejecutar pruebas locales. No incluye el historial del chat. Elige entre 3 y 10 llamadas, con 600 segundos y dos intentos. Comprueba los destinos y esfuerzos en la confirmación nativa.
- Abre **Delegación, contexto y memoria** para añadir rutas de lectura y una consulta opcional al grafo. Todos los ejecutores reciben esas entradas. Cada tarea puede consultar los archivos modificados por sus dependencias directas. El revisor recibe objetivo, diferencias y pruebas. Si coincide con el coordinador en conexión y modelo recibe también plan, originales, contexto y memoria. Consulta los [límites de lectura y revisión](../../piloto/CICLO.md#delegacion-m46e).
- **Automático** permite repartir el trabajo al iniciar. **Revisar el plan** pausa antes de ejecutar. Comprueba los encargos, rutas y dependencias y pulsa **Reanudar** o **Cancelar objetivo**. **Adaptativo** puede asignar todos los editables a un solo ejecutor según la complejidad y el presupuesto. Con verificación asistida o cuota gestionada pasa a automático. La elección explícita del formulario prevalece sobre la política del proyecto.
- El selector usa un modelo ejecutor y admite de una a cuatro tareas simultáneas, inicialmente una. Las dependencias y las escrituras sobre la misma ruta imponen orden. La API genérica trabaja en exclusiva y la cuota gestionada limita la ejecución a una tarea por turno. Si el proyecto reserva la coordinación, ni el coordinador guardado ni el elegido temporalmente pueden ejecutar.
- `/goal` abre el objetivo del hilo. Usa `/goal status`, `/goal pause`, `/goal resume` o `/goal cancel` según las acciones disponibles. `/goal clear` solicita cancelar, conserva el registro. Tras reiniciar se consulta el último ciclo sin reenviar la tarea. Para recuperación avanzada usa Legion CLI.
- **Ver propuesta** abre el parche en una ventana nativa de macOS. **Cambios** muestra los archivos, el recuento de líneas y el código con altas en verde y bajas en rojo. En **Informe** puedes consultar el objetivo, las verificaciones, el dictamen del revisor y el plan.
- Revisa la propuesta antes de **Aprobar** o **Rechazar**. **Aplicar** requiere otra confirmación y modifica los archivos. El commit y la publicación quedan en Git.
- Tras aplicar, Daedalus actualiza Git y el árbol de archivos. Si el documento abierto cambió en disco y estaba limpio, se recarga. Si tenías cambios sin guardar, se conserva tu edición con un aviso. Copia el texto que quieras conservar antes de recargar. Las diferencias antiguas se cierran.

## Prueba aislada

```sh
sh apps/macos/Daedalus/test.sh
sh apps/macos/Diagnostic/build.sh
python3 piloto/aceptacion_d017.py
```

La primera prueba ejecuta la interfaz empaquetada. Crea dos repositorios y un perfil temporales, lee un archivo y su diferencia de Git, envía un turno a Cabra y comprueba el historial y el borrador tras cerrar y reabrir la pestaña. Comprueba guardado, conflictos, cambios pendientes al alternar proyectos, marcador UTF-8 y finales de línea mixtos. Valida los destinos de las acciones de macOS sin abrir aplicaciones externas. También modifica y relee un archivo de 128 KiB, verifica Enter, Mayús+Enter, el modo estricto y la cancelación con historial y archivo. En modo de prueba intercepta el envío directo antes de llamar al proveedor. Dos nuevos arranques comprueban los borradores de ambos proyectos y la ausencia de una carpeta. El script prepara y retira un archivo, cancela un commit, crea otro y lo publica contra un remoto bare temporal. Las confirmaciones de prueba se simulan para datos concretos dentro de ese entorno. Se compara el hash, el mensaje y el único archivo publicado. Dos sesiones de `/bin/sh` verifican rutas, tamaño, interrupción, procesos, aislamiento y cierre. El diagnóstico comprueba por separado la reconexión del cliente Swift compartido.

### Aceptación M3.9.5

Desde la raíz del repositorio, con las dependencias de escritorio instaladas, ejecuta ambas órdenes con la misma ruta de aplicación.

```sh
export DAEDALUS_APP=target/M395/Daedalus.app
sh apps/macos/Daedalus/build.sh
sh apps/macos/Daedalus/test.sh
```

El ensayo arranca la aplicación empaquetada y copias temporales firmadas localmente. Las copias instrumentadas usan perfiles desechables, controles nativos simulados y ejecutables de prueba. No necesitas cuentas de modelos.

- **Modelos y cuotas.** `test-goals.sh` verifica que un nombre con dos conexiones requiere una elección, el esfuerzo fijo y los niveles por función. Un Enter llega una sola vez al simulador con el mensaje sin contexto. El registro contiene ese envío, la planificación, la ejecución y la revisión. El objetivo en espera por reserva no añade llamadas. Al cambiar de proyecto se comprueban los contadores de chat y la autorización del planificador.
- **Adjuntos y Git.** `test-lifecycle.sh` usa [acceptance.js](acceptance.js) en una copia de la app. Cambia un adjunto durante la revisión y comprueba que no se registra el envío. Contrasta el contenido en disco, el índice y el commit tras cancelar, provocar una edición concurrente y descartar solo la parte sin preparar.
- **Recuperación.** En cuatro arranques se archiva y restaura un hilo, se cancela la revisión y se interrumpe la transacción con un disparador SQLite temporal. El ensayo instala y retira el disparador con el auxiliar cerrado. Tras reintentar el borrado se verifican las decisiones, sus fuentes, las claves foráneas, la búsqueda y el adjunto del otro hilo. Esta prueba simula un error transaccional, sin cortar la alimentación del equipo.

### Aceptación M4.5

Ejecuta desde la raíz en macOS arm64 con las dependencias de escritorio y Cargo ya instaladas. Deja que Reloj mantenga el foco en las fases de interacción. Cambiar de aplicación interrumpe el ensayo.

```sh
set -e
bash piloto/d024/accept.sh checks
bash piloto/d024/accept.sh tests
export DAEDALUS_APP="$PWD/target/M456/Daedalus.app"
sh apps/macos/Daedalus/build.sh
codesign --verify --deep --strict "$DAEDALUS_APP"
sh apps/macos/Daedalus/test.sh
sh apps/macos/Daedalus/test-goals.sh --dirty-test
```

La primera batería incluye los contratos normalmente omitidos que requieren sockets y procesos locales. La segunda usa el cliente empaquetado y perfiles desechables. Las aprobaciones nativas se simulan en el ensayo. Las ventanas de Reloj, SQLite, la terminal y Git se ejecutan localmente.

- `test-m45.sh` comprueba también que un turno de 520 fragmentos conserva el mensaje inicial y la respuesta íntegra al reiniciar. Permite quitar un adjunto heredado sin perder el texto del borrador.
- `test-m45.sh` cierra y vuelve a abrir A, deniega la observación y comprueba la respuesta local del chat. Con B activo, rechaza peticiones de A y de un hilo ajeno. Reinicia con una restauración pendiente y con un perfil ilegible, comprueba los avisos y verifica que el archivo no cambia.
- `test-clock.sh` ejercita las interrupciones y el cambio manual. Un resultado ilegible debe quedar sin verificar. La comprobación del formato incluye detener tras escribir y restaurar desde un proceso nuevo.
- `test-goals.sh`, `test-lifecycle.sh` y la prueba principal conservan la cobertura de M3. La transacción de borrado y la búsqueda se verifican en la base temporal. Las credenciales y los servicios externos quedan fuera del ensayo.

### Aceptación integral M4.5.6

Para repetir la parte local, ejecuta la batería anterior y la verificación conjunta de [Rust, Swift y TypeScript](#verificar-daedalus-desde-legion-m453). El ensayo adicional con `--dirty-test` conserva la edición sin guardar al aplicar un parche. Usa agentes simulados y no consume cuota.

En macOS arm64 pasaron las 366 pruebas Rust, incluidos 118 contratos, el formato, la compilación, Clippy con avisos como errores, la firma local y las pruebas gráficas. En una ejecución separada, Legion verificó el repositorio con 11 comandos y registró 205 pruebas Rust, una de Node y una de Swift. El ensayo de estabilidad guardó el borrador de B durante el commit de A.

El ensayo con proveedores se hizo por separado sobre `7eaff0c` en macOS arm64. La CLI se conectó por socket privado al host incluido en la app con un perfil y una base desechables. Se autorizó solo un ejemplo Rust sintético de paginación. Para repetirlo se necesita autorización de cuota nueva.

- DeepSeek V4.1 Flash Fast de OpenCode Go planificó y revisó. Codex Luna ejecutó una subtarea. Esfuerzo bajo, tres llamadas de Legion, un intento, sin reintentos.
- Antes del cambio pasaban 3 de 5 casos. Fallaban la página parcial y el límite de `u64`. El parche sustituyó solo `items / size` por `items.div_ceil(size)` y conservó la protección frente a tamaño cero.
- Se comprobó el diff antes de autorizar y aplicar con permisos separados. Pasaron los cinco casos y Clippy tras la aplicación. La lectura posterior al cierre del host confirmó un único evento de aplicación.

El ensayo real valida el host y los adaptadores. La interacción gráfica con proveedores reales sobre el propio Daedalus queda para M4.6. Windows, Linux y el uso diario prolongado quedan fuera de esta aceptación.

## Regresión de estabilidad (macOS)

`sh apps/macos/Daedalus/test-session.sh` usa el cliente Swift y el host real con un entorno mínimo. Comprueba la ruta del ejecutable simulado antes de registrar una cuenta en A, espera seis segundos y verifica que la terminal de B conserva el mismo proceso al renovar el permiso. No usa cuentas reales.

`sh apps/macos/Daedalus/test-stability.sh` usa una copia firmada temporal y dos proyectos de prueba. Verifica las dos primeras páginas del explorador y la última entrada de Git con 3000 archivos, una apertura de terminal fallida, el bloqueo de cierre durante un commit con dos segundos de espera, el tiempo de guardado y lectura en otro proyecto y la recuperación de tres archivos dañados. La medición es local y no se transmite.

## Verificar Daedalus desde Legion (M4.5.3)

En macOS, desde la raíz y con las dependencias ya instaladas, puedes comprobar los tres componentes sin invocar modelos.

```sh
cargo build --locked -p legion-cli
target/debug/legion --db target/check-local.sqlite3 verify \
  --file apps/macos/Daedalus/Bridge.swift --file apps/desktop/src/Goals.tsx \
  --file tests/contracts/session.rs --file Cargo.toml
```

- **Rust** usa la caché local de Cargo y busca también las herramientas en `$CARGO_HOME/bin` o `~/.cargo/bin`. Los manifiestos se pueden seleccionar para verificar el componente. Siguen protegidos frente a ediciones del agente.
- **Swift** usa los grupos declarados en `apps/macos/legion-swift.json`. Comprueba los tipos de la app, el diagnóstico y Reloj. Compila y ejecuta la prueba de restauración en una carpeta temporal. Un archivo Swift fuera de los grupos bloquea la verificación. Este flujo no empaqueta la app ni cubre proyectos SwiftPM arbitrarios.
- **TypeScript** requiere `tsconfig.json`, el script `check` con `tsc --noEmit` y `package-lock.json`. Instala antes las dependencias con `npm ci` en `apps/desktop`. Usa un Node capaz de importar TypeScript desde las pruebas. Legion compara los metadatos de instalación con el bloqueo y permite lectura de las dependencias locales en el laboratorio. Trabaja solo con instalaciones de confianza. La verificación ejecuta tipos, compilación y pruebas de Node, con salidas temporales y sin red.
