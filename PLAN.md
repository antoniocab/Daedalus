# Daedalus · Plan de desarrollo local

**Revisión 39 · Aceptación conjunta de M3 y M4**\
**Producto** · Aplicación de escritorio gratuita para macOS, Windows y Linux.\
**Motor** · Legion en Rust. **Coordinación** · Adaptador intercambiable. Cualquier conexión apta puede dirigir el equipo y, si se autoriza, participar. **Estado** · Legion `0.1.0-dev` superó la [aceptación D-024.24](piloto/d024/RESULTADOS.md#d-02424) en macOS arm64. Legion queda como candidato a alpha sin cambio de versión. La [interfaz de macOS](apps/desktop/README.md) conecta el chat y las herramientas del proyecto con Legion. Computer Use se limita al Reloj de ensayo. [Guía de uso](README.es.md).

[Principios y prueba de la cabra](README.md) · [Explorar la interfaz](Mapa.html) · [Especificación de Computer Use](COMPUTER_USE.md) · [Piloto y pruebas de aceptación](piloto/README.md)

> Abro un proyecto y hablo con Daedalus. Puedo preguntar, encargar un cambio o pedir que lo pruebe en una ventana real. Reviso el resultado en el mismo hilo y decido qué llega a Git.

**Los modelos son reemplazables. El conocimiento pertenece al usuario. La infraestructura es independiente del proveedor.** Estos principios se comprueban con los casos D-004, D-005 y D-006 del piloto. La memoria y los adaptadores se diseñan como partes del motor desde el primer hito.

### Compromisos permanentes

Conservar la prueba de la cabra 🐐 como prueba de independencia del proveedor. Daedalus y Legion tendrán **cero telemetría**. Quedan fuera la analítica remota, los identificadores de seguimiento y el envío automático de errores, incluso anonimizados. D-022 mantiene los contadores en el dispositivo. Para consultar la cuota de una cuenta se utilizará el servicio elegido por el usuario, sin enviarle el historial local de consumo.

Los informes de fallos serán voluntarios. El usuario decide si abre una incidencia y qué comparte. No adjuntar automáticamente registros, rutas, capturas, conversaciones ni archivos. Distinguir las conexiones propias de las que realizan las herramientas externas y documentar sus límites.

**Criterio de aceptación.** Con adaptadores simulados, observar las conexiones salientes al iniciar, abrir un proyecto, ejecutar una tarea, provocar un fallo y reiniciar. Comprobar que no hay intentos de envío ni colas de informes pendientes al recuperar la conexión. Con un proveedor habilitado, comprobar que Daedalus solo contacta con los destinos necesarios para las funciones solicitadas.

**La ubicación del motor es independiente de la interfaz.** El motor de escritorio funciona sin un servidor de Daedalus. Los proveedores externos requieren su propia conexión. El usuario puede elegir un motor remoto para proyectos concretos cuando esté disponible Legion Server. El alojamiento en un homelab siempre será opcional.

## 1. La pantalla habitual

[Explorar la maqueta unificada en los tres sistemas](Mapa.html#demo)

**La conversación ocupa el centro de la ventana.** El usuario puede hablar con el modelo elegido sin crear una tarea, elegir ejecutor ni conceder permisos de escritorio. Los pasos de los agentes aparecen en el mismo hilo, plegados por defecto. Un fallo o una solicitud de permiso se muestra de inmediato. La única vista que sustituye temporalmente al chat es el editor, al abrir de forma explícita un archivo de texto. Las operaciones de archivos, Git y equipo conservan la conversación, el borrador, los adjuntos y la posición de lectura.

| Zona | Comportamiento |
|---|---|
| Pestañas de proyecto | Una por raíz de trabajo, con nombre, estado del objetivo, cambios sin guardar y botón de cierre. El botón **+** abre otro proyecto. |
| Barra lateral plegable | Selector de proyecto, pestañas **Archivos** y **Git**, conversaciones recientes y archivadas por repositorio, memoria y estado de Legion. Se puede ajustar su anchura. Solo la pestaña **Git** contiene el comparador de cambios. |
| Cabecera | Título del hilo, nueva conversación, cuotas, terminal y acceso directo a la pestaña Git. Los controles de ventana y atajos siguen las convenciones del sistema. |
| Conversación | Respuesta progresiva, bloques de código de solo lectura, enlaces a archivos, pasos desplegables, pruebas y botón **Revisar cambios** que selecciona el archivo en la pestaña Git. Cancelar una ejecución deja visible el trabajo realizado. |
| Compositor | Texto multilínea, adjuntos por botón o arrastre, modos Directo y Equipo, modelos por función, esfuerzo, cuotas, contexto y nivel de autonomía. Enter envía y Mayús+Enter inserta una línea. Se muestran proyecto y rama. |
| Comandos | Escribir `/` en el compositor abre un menú filtrable. El progreso de `/goal` aparece encima del compositor del hilo propietario. |
| Editor contextual | Se abre al elegir un archivo de texto en **Archivos**. Cerrar devuelve al chat conservando el borrador. Sin panel de edición permanente. |
| Memoria del proyecto | Acceso secundario desde el hilo. **Ver fuentes** abre decisiones, archivos, pruebas y revisiones relacionadas. Se puede fijar, corregir, eliminar o excluir un recuerdo del siguiente envío. |
| Panel inferior | Terminal interactiva independiente y plegable. Se abre en el proyecto o en la copia de la tarea, con la ruta visible. |
| Computer Use | Aparece en una tarjeta del hilo al pedir una prueba visual o un ajuste autorizado. Muestra destino, actividad, evidencias y **Detener**. Al terminar queda un resumen plegable. |

**Cómo leer la maqueta.** Cambia entre macOS, Windows y Linux en el selector inferior. Abre la terminal, escribe un borrador y cambia de sistema. Se conservan el hilo, el proyecto, la edición y el estado de Git. «Sin foco» simula una ventana inactiva. Los controles y materiales son ilustrativos. La maqueta funciona sin conexión con datos de ejemplo. En «Formato del reloj» puedes revisar un parche. En «Prueba en ventana» puedes ensayar permisos de Computer Use.

### Varias carpetas a la vez

**Un proyecto por pestaña, varias conversaciones por proyecto.** Las pestañas superiores identifican carpetas de trabajo. Los hilos permanecen en la barra lateral. Al pulsar **+**, el cliente abre el selector de carpeta del sistema. Si la misma raíz ya está abierta, se enfoca su pestaña. Dos worktrees diferentes del mismo repositorio pueden abrirse por separado. Mostrar la ruta y la rama cuando coincidan los nombres.

- **Estado propio.** Cada pestaña conserva explorador, rama, índice, diffs, terminal, historial, configuración del equipo, objetivos y permisos. Cada hilo conserva su borrador y adjuntos. El editor conserva archivo, posición y texto sin guardar al cambiar de proyecto.
- **Trabajo simultáneo.** Legion identifica cada evento por proyecto, hilo, objetivo y tarea. Las pruebas o delegaciones pueden continuar en otra pestaña. Al recibir una respuesta, el cliente la coloca en su hilo de origen y señala actividad o espera de permiso. Cambiar de pestaña nunca redirige una acción ni autoriza el uso de otra ventana.
- **Límites compartidos.** Presupuesto y concurrencia por proveedor, bloqueo por recurso real de Git y una única sesión de entrada de escritorio. Los cambios de foco que comprometan una prueba visual la pausan. Las aprobaciones indican siempre proyecto y destino.
- **Cierre y recuperación.** Ofrecer guardar, descartar o cancelar ante una edición pendiente. Si hay actividad, ofrecer dejarla en segundo plano con acceso a Detener, detenerla o cancelar el cierre. Al reiniciar, recuperar pestañas e hilos sin repetir operaciones ni renovar permisos automáticamente.
- **Atajos previstos en la interfaz compartida.** ⌘/Ctrl+T abre una carpeta, Ctrl+Tab recorre proyectos y ⌘/Ctrl+W cierra primero el editor si está abierto. Sin editor, cierra la pestaña con las comprobaciones anteriores.

### Comandos del chat y objetivos persistentes

El menú de comandos pertenece a Daedalus y funciona con independencia del proveedor. La interacción toma como referencia los [comandos de Codex](https://learn.chatgpt.com/docs/reference/slash-commands). La lista siguiente es el contrato propio de Daedalus. Los adaptadores pueden declarar extensiones bajo un prefijo sin reemplazar los comandos comunes.

**Interacción.** Una barra al principio del borrador abre el menú. Filtrar por nombre o descripción, navegar con ↑/↓, completar con Tab, confirmar con Enter y cerrar con Escape. Mayús+Enter inserta una línea. Reconocer solo entradas explícitas del usuario. Una ruta, una cita, un archivo pegado o la respuesta de un agente nunca ejecutan órdenes. Mostrar el motivo si falta una capacidad.

| Comandos | Acción prevista |
|---|---|
| `/goal <objetivo>` · `/goal` | Establecer un objetivo persistente o consultar y gestionar el existente. `/goal pause`, `/goal resume`, `/goal edit` y `/goal clear` también están disponibles como controles. |
| `/plan` · `/review` · `/test` | Preparar un plan, solicitar revisión o ejecutar las pruebas autorizadas de la tarea. |
| `/audit` · propuesta | [Auditoría independiente](#modo-auditoria) de un commit o conjunto de cambios con presupuesto y evidencias locales. |
| `/new` · `/resume` · `/fork` · `/compact` · `/clear` | Crear, retomar, bifurcar o resumir el hilo. Limpiar el contexto visible conserva el historial y la memoria. Un hilo derivado no hereda tareas activas ni permisos. |
| `/model` · `/agents` · `/permissions` · `/mcp` | Elegir modelo, configurar el equipo, revisar permisos y gestionar [conexiones MCP de Legion Server](#legion-server-mcp). |
| `/status` · `/memory` · `/help` | Consultar tarea, objetivo, proveedor, cuotas conocidas, fuentes del grafo y catálogo de comandos. |
| `/git` · `/diff` · `/commit` · `/terminal` | Abrir Git, ver diferencias solo en Git, preparar el mensaje de commit o abrir la terminal del proyecto. Ningún comando publica por sí solo. |
| `/init` · `/stop` | Proponer un archivo de instrucciones para revisión o detener la ejecución activa del hilo. |

![Menú filtrable de comandos al escribir una barra](Comandos.png)

**Ciclo de /goal.** Por ejemplo, `/goal Corrige el reloj para que 65 segundos se vean como 01:05 y pasen las dos pruebas`. Legion registra la meta y sus criterios de aceptación, prepara pasos y ejecuta los permitidos hasta verificar el resultado o encontrar un bloqueo. El objetivo sigue vinculado al proyecto y al hilo que lo inició aunque otro proyecto esté seleccionado. No se convierte en una instrucción global. Inicialmente habrá un objetivo activo por hilo y una operación de escritura por proyecto.

1. Mostrar progreso, última evidencia, próximos pasos, límites de tiempo, intentos y coste cuando se conozca. Un mensaje posterior puede aclarar el objetivo. Cambiar los criterios invalida únicamente los pasos afectados.
2. Continuar con el siguiente paso autorizado al recibir el resultado anterior. Pausar ante un presupuesto agotado, falta de progreso, permiso pendiente, conflicto o efecto incierto. Mantener el control de parada disponible.
3. Guardar un punto de control al completar cada paso. Reanudar desde el último resultado comprobado después de reconciliar el repositorio. Al cambiar de coordinador, conservar objetivo y presupuesto. Una nueva sesión de escritorio necesita autorización.
4. Declarar el objetivo cumplido con evidencias aplicables a la revisión actual. Si queda una decisión manual, indicarla. Quitar el objetivo detiene su continuidad y conserva los cambios, la conversación y las evidencias. No supone aprobar un parche, commit o push.

![Objetivo activo y controles del hilo en Reloj](Objetivo.png)

**Alcance de la maqueta.** Dos proyectos y un selector de demostración permiten cambiar de contexto, editar texto en memoria y manejar objetivos de ejemplo. La maqueta limita los objetivos a uno por proyecto y conserva el estado mientras la página siga abierta. Los comandos de agentes y sistema solo muestran su intención. No ejecutan herramientas reales. El contenido de la simulación se reinicia al recargar la página.

## 2. Una interfaz de escritorio, un motor

Una sola implementación de las pestañas, el chat, el explorador, el editor contextual, Git, la terminal y los permisos. Una función nueva se añade una vez y comparte estado y pruebas. Legion sigue en Rust como proceso independiente. El cliente se comunica con legion-host mediante legion-protocol y deja la cola, SQLite y las autorizaciones en el host.

M3.1 empaqueta React y TypeScript como recursos locales. En macOS se reutiliza el cliente Swift de D-017 con AppKit y WKWebView para aprovechar la negociación y los permisos ya probados. El puente se concentra en `platform.ts` y el adaptador nativo. Tauri 2 sigue siendo una opción para evaluar al portar la misma interfaz a Windows y Linux. Legion Server es independiente y opcional.

Un módulo de plataforma expone capacidades, acciones, atajos y preferencias. Los componentes consumen variables de estilo comunes para superficie, radio, margen de ventana y tipografía. El sistema gestiona menús, selectores de archivo, arrastre y controles de ventana siempre que sea posible. Las excepciones se resuelven en el adaptador de escritorio, sin bifurcar pantallas.

| Plataforma | Interfaz y experiencia | Integración de escritorio | Entrega prevista |
|---|---|---|---|
| **macOS** | Semáforo a la izquierda y atajos ⌘. Usar materiales de macOS cuando estén disponibles y validar la integración con Liquid Glass. | [NSWorkspace](https://developer.apple.com/documentation/appkit/nsworkspace) para abrir y revelar en Finder. Terminal sobre PTY. | Aplicación .app para Apple Silicon en la primera validación. Preparar firma y notarización para distribución. |
| **Windows** | Controles a la derecha, atajos Ctrl y acción principal a la izquierda en confirmaciones. Evaluar Mica o Acrylic cuando estén disponibles. | Explorador de archivos, aplicaciones predeterminadas y terminal con [ConPTY](https://learn.microsoft.com/en-us/windows/console/pseudoconsoles). | Paquete MSIX. Probar instalación, actualización y detección de CLI en una cuenta nueva. |
| **Linux** | Respetar las decoraciones, el tema y el escalado del escritorio. Ctrl para los atajos habituales. La maqueta toma GNOME como ejemplo. | Gestor de archivos del usuario y terminal sobre PTY. Si el gestor no permite seleccionar el archivo, abrir la carpeta contenedora. | Paquete de prueba para una distribución de referencia. Validar Wayland y X11 por separado. |

**Validación.** Validar primero en Mac. En M0 abrir la misma vista y negociar capacidades en los tres sistemas. En producción, detectar el entorno automáticamente. El selector de simulación queda en desarrollo. Usar una superficie sólida con borde discreto sin foco, con transparencia reducida o sin soporte de materiales. Probar teclado, contraste, lectores de pantalla, escalado y restauración del borrador. Mantener pruebas específicas para instalación, terminal y Computer Use.

### M3.1 · Primera ventana del escritorio

- [x] [Construir y probar Daedalus.app](apps/desktop/README.md) con ventana nativa, barra lateral adaptable, selector de carpeta, pestañas aisladas y el icono C4.
- [x] Comprobar el chat de Cabra con historial y borradores al reabrir el proyecto, lectura de texto y diferencias de Git en dos repositorios temporales. Mantener el host de Legion independiente y la confirmación de envíos externos.
- [x] Validar un proveedor real desde Daedalus.app con confirmación nativa. En M3.1 (`2eac5b3`), OpenCode Go con `opencode-go/deepseek-v4.1-flash-fast` respondió `DAEDALUS 43` a una petición de sumar 17 y 26. Se envió un único mensaje desde un proyecto vacío, sin adjuntos ni historial. La interfaz mostró la respuesta y volvió a habilitar el selector.

### M3.2 · Historial, documentos y recuperación del escritorio

- [x] Seleccionar hasta 20 turnos completos del mismo hilo, con 16 KiB de contexto. Mostrar el envío exacto y verificar la confirmación en Legion. Sin selección por defecto.
- [x] Leer respuestas paginadas de Legion y navegar por documentos UTF-8 de hasta 128 KiB. Comprobar una línea larga con caracteres multibyte en cinco páginas.
- [x] Restaurar el orden de las pestañas, el proyecto activo y el hilo elegido al reiniciar. Recuperar los borradores desde Legion. Avisar si falta una carpeta o cambia de identidad. Ensayar tres arranques aislados con la [aplicación empaquetada](apps/desktop/README.md).

### M3.3 · Editor contextual y acciones de macOS

- [x] Editar y guardar documentos UTF-8 de hasta 128 KiB en Archivos. CodeMirror 6 se empaqueta con la app. Cada proyecto conserva su edición al cambiar de pestaña. Git muestra diferencias de solo lectura.
- [x] Guardar con el permiso de escritura de Legion y comprobar la revisión en disco. Probar conflictos, paginación de escritura, marcador UTF-8, finales mixtos y cancelación del cierre con cambios pendientes.
- [x] Abrir externamente, elegir aplicación y mostrar en Finder. Comprobar la identidad del destino autorizado antes de entregarlo a macOS.

### M3.4 · Preparar, confirmar y publicar desde Git

- [x] Preparar y retirar por archivo, comparar el índice y el árbol de trabajo y conservar el mensaje de commit al cancelar.
- [x] Revisar cada operación en macOS, conceder su permiso independiente y comprobar la revisión en Legion. Crear un commit local del índice y publicar por separado la rama actual en `origin`, sin forzar ni reintentar.
- [x] Probar desde Daedalus.app con un repositorio temporal y un remoto local vacío. Verificar el hash, mensaje y contenido publicados y la exclusión de archivos sin preparar.

### M3.5 · Terminal integrada

- [x] Panel xterm.js local, redimensionable y con una PTY por proyecto. Selector de shell de macOS, directorio y rama iniciales, interrupción y gestión de procesos de la sesión.
- [x] Conservar la sesión al ocultar el panel, cambiar de proyecto o utilizar Git, el editor y el chat. Cerrar la PTY al cerrar el proyecto. No reanudar comandos al volver a abrir la app.
- [x] Probar dos shells independientes, tamaño con `stty`, interrupción, código de salida, cierre y nueva sesión sin estado heredado.

### M3.6 · Comandos y objetivos desde el chat

- [x] Menú local con filtro y teclado. Incluye `/goal`, `/help`, `/new`, `/resume`, `/clear`, `/stop`, `/model`, `/status`, `/git`, `/diff`, `/commit` y `/terminal`. Los comandos desconocidos se quedan en el cliente.
- [x] Revisar archivos, equipo, modelos y presupuesto antes de iniciar un ciclo autónomo. Recuperar el último ciclo del hilo por IPC. Mostrar fase, progreso y acciones de Legion. Separar aprobación, rechazo y aplicación con revisión nativa.
- [x] Verificación en macOS con OpenCode y Codex simulados, un proyecto Rust temporal, ejecución de las pruebas tras aplicar y reinicio sin repetir llamadas.
- [x] Revisión nativa de parches de /goal en macOS. Mostrar diferencias unificadas e informe por separado al consultar, aprobar y aplicar. Conservar el recibo de Legion en el puente.
### M3.7 · Equipo y proveedores por proyecto

- [x] Abrir la configuración desde la cabecera o con `/agents`, `/providers` y `/effort`. Consultar las capacidades de Legion y detectar las CLI sin iniciarlas.
- [x] Configurar el modo directo, los roles nativos de Claude y los equipos con coordinador, participación, ejecutores y preferencia de ejecución. Usar la selección en `/goal`.
- [x] Guardar identificadores de modelo por proveedor y proyecto en el perfil local. Mantener el proveedor del chat independiente y la confirmación de los envíos.
- [x] Ajustar el esfuerzo manual o automático con tres niveles de complejidad y escala opcional del ejecutor.
### M3.8 · Cuotas y ventanas de uso

- [x] Abrir `/usage` o **Equipo → Cuotas**. Mostrar turnos locales por separado de las lecturas por cuenta, con las ventanas de cada proveedor, saldo, hora de reinicio y caducidad.
- [x] Registrar y retirar alias. Leer la caché sin red y confirmar cada actualización manual en macOS. El registro no inicia sesión.
- [x] Autorizar por proyecto la gestión de cuota al iniciar Legion. Conservar el modo manual por defecto en `/goal` y ofrecer políticas equilibrada, de ahorro y nocturna, coste estimado y prioridad.
- [x] Probar dos alias, límites de cinco horas y siete días, caducidad y una espera cancelable sin llamar al modelo con una fuente de Claude simulada.
- [ ] Validar con cuentas reales la aceptación de cuotas indicada en D-022. No agotar las cuentas para forzar una espera.
- [ ] Completar el catálogo previsto y la memoria. Validar accesibilidad, materiales de macOS y adaptadores de Windows y Linux.

### M3.9 · Compositor, Git y memoria de las conversaciones

**Aceptación local superada en macOS con proveedores simulados.** Mantener la interfaz común con el chat en el centro. La barra lateral reúne Archivos, Git, conversaciones y Memoria del proyecto. La cabecera da acceso a cuotas y terminal. El compositor muestra quién recibirá el siguiente mensaje, con qué contexto y qué cuota comparte.

#### M3.9.1 · Modelos, equipos y cuotas

- [x] Usar la variante transparente de C4 en las vistas internas, con el ala y el arco azul de la D sin la base negra. Conservar el C4 original para el icono del sistema y el Dock.
- [x] **Selector plegable, cerrado por defecto.** En Directo, resumir modelo y esfuerzo en un botón. En Equipo, mostrar el coordinador y el número de funciones adicionales. Desplegar sobre el campo de texto y recoger con Listo, Escape o el mismo botón. Comprobar que en pantallas pequeñas no se pierde el borrador ni se oculta el botón de envío.
- [x] **El modelo es la elección principal.** Dentro del desplegable, elegir modelo y esfuerzo juntos desde un catálogo único. Evitar marcas de proveedor en el selector y en el resumen. Reservar los identificadores manuales para ajustes avanzados.
- [x] En Equipo, elegir modelo y esfuerzo de forma independiente para cada función activa. Mostrar quién coordina y revisa, quién ejecuta y si el coordinador participa. Permitir repetir un modelo con esfuerzos distintos. Alternar Directo y Equipo sin perder el borrador ni las elecciones de cada modo. Distinguir el próximo envío de los valores predeterminados del proyecto.
- [x] Ofrecer **Auto** y únicamente los niveles de esfuerzo declarados por el adaptador para la conexión seleccionada. Si el esfuerzo es fijo, indicarlo sin ofrecer un selector falso. Al cambiar de modelo, validar el nivel anterior y mostrar cualquier ajuste necesario antes de enviar.
- [x] Si el mismo modelo está disponible en varias conexiones, mostrarlo una sola vez. Usar la conexión elegida para el proyecto o pedir que se elija una vez si hay ambigüedad. Elegir la conexión en el selector cuando hay varias y consultar sus alias en Cuotas. Las credenciales y la cuenta activa siguen en la herramienta oficial. Identificar el destino al autorizar el envío de contexto. Nunca cambiar de cuenta, proveedor o modelo en silencio.
- [x] Mantener los medidores fuera de la barra plegada. En **Cuotas** y `/usage`, identificar juntos el modelo y su proveedor, sin inventar disponibilidad ni saldos. Agrupar modelos y alias de la misma cuenta. Distinguir las ventanas de cinco horas y siete días cuando existan. Detallar reinicios en hora local, antigüedad y lecturas ausentes o caducadas. Leer la caché al abrir y conservar la confirmación de actualización de M3.8.
- [x] Conectar `/model` y `/agents` con los mismos selectores. Para objetivos, conservar las políticas manual, equilibrada, de ahorro y nocturna. Si se protege una reserva, explicar la espera y mostrar la próxima comprobación y la opción de cancelar.

**Aceptación local de M3.9.1.** En macOS, ventana de 840 × 550, catálogo configurado por proyecto y conexiones simuladas. El mismo modelo recibió esfuerzo bajo al coordinar y alto al revisar. El ejecutor recibió medio. Se comprobaron esfuerzo fijo, nombre duplicado, borrador, permiso de participación, reserva protegida y reinicio sin repetir llamadas.

**Límites de la detección local en M3.9.1.** Seguimiento en [Model Discovery](#model-discovery). No se consultan catálogos externos, niveles efectivos por suscripción ni credenciales. Pendiente validar las variantes con cuentas reales y seleccionar perfiles autenticados independientes dentro del mismo adaptador. La confirmación de mensajes sigue activa hasta M3.9.2.

#### M3.9.2 · Enviar desde el chat

- [x] **Enter** o **Enviar** manda el mensaje ordinario al destino visible sin ventana adicional. **Mayús+Enter** inserta una línea. Ofrecer un modo estricto opcional que pida confirmación en cada envío.
- [x] Mostrar el alcance junto al borrador, por defecto solo el mensaje. Permitir revisar y autorizar explícitamente historial, adjuntos y recuerdos antes de compartirlos. Si cambia el destinatario o el contenido autorizado, invalidar la autorización anterior y volver a revisar el contexto afectado.
- [x] Mantener la validación del contenido y los permisos en Legion. Cancelar conserva el borrador y evita el envío. El chat ordinario no concede permisos para ejecutar objetivos, aprobar o aplicar parches, modificar Git ni publicar.

#### M3.9.3 · Git por archivo

- [x] **Git → Cambios → Descartar cambios**. Mostrar una flecha de retorno junto a Preparar en cada archivo modificado bajo seguimiento. Comparar el archivo con el índice y confirmar la ruta y el diff antes de restaurar únicamente los cambios sin preparar. Mantener intactos el índice y los commits. En Preparados, Retirar sigue conservando los cambios en disco.
- [x] Añadir permiso específico en Legion y vincular la confirmación al proyecto, la ruta y las versiones revisadas. Si cambia el índice o el archivo, pedir otra revisión. Bloquear archivos nuevos, conflictos, enlaces y ediciones sin guardar. Probar cancelación, cambio concurrente y archivo parcialmente preparado. Actualizar editor, estado y diff al terminar.

**Alcance de M3.9.3.** El permiso de un uso `discard` permite restaurar el contenido UTF-8 de un archivo regular de hasta 128 KiB por versión. La revisión paginada muestra la diferencia entre índice y disco. Se conservan los permisos del archivo. Los cambios exclusivos de modo quedan fuera. El editor recarga la versión restaurada si sigue limpio y se cierra la vista de diferencias obsoleta.

#### M3.9.4 · Archivar, recuperar y borrar conversaciones

- [x] Ofrecer **Archivar** y **Borrar** por conversación. Archivar oculta el hilo de recientes sin perder mensajes, borradores, adjuntos ni enlaces al grafo. Permitir abrirlo y restaurarlo desde **Archivadas** en el mismo proyecto.
- [x] Antes de borrar, identificar el hilo y mostrar qué se eliminará. Si hay una ejecución activa, permitir volver al hilo o detenerla y esperar su cierre antes de borrar. Cancelar la revisión deja todo intacto.
- [x] En **Conservar en el grafo**, listar las decisiones vinculadas con su estado y una casilla por decisión. Preseleccionar las confirmadas y dejar sin marcar las sugerencias pendientes. Permitir conservar todas, algunas o ninguna de las decisiones exclusivas del hilo. Identificar las compartidas y mantener sus otras fuentes.
- [x] Tras confirmar, eliminar mensajes, borradores, adjuntos exclusivos y vínculos al hilo. Eliminar los recuerdos exclusivos descartados y sus entradas de búsqueda. Conservar únicamente el resumen, la justificación y las evidencias independientes autorizadas de las decisiones elegidas. Evitar copias del texto borrado y enlaces rotos. Mantener archivos del proyecto, commits y recursos compartidos.
- [x] Desde **Memoria del proyecto**, consultar, corregir, fijar, excluir del próximo envío o eliminar recuerdos. Conservar una decisión no autoriza a enviarla automáticamente a un proveedor.
- [x] Ejecutar las operaciones en Legion mediante el protocolo, aisladas por proyecto. Hacer atómicos los cambios de historial y grafo, con limpieza recuperable de adjuntos exclusivos. Explicar el alcance del borrado local y el tratamiento de copias de seguridad previas.

**Alcance de M3.9.4.** El esquema 12 guarda fuentes explícitas por proyecto e hilo y las incluye en la memoria portable. Los adjuntos contienen rutas, sin copias gestionadas en disco. La transacción limpia las referencias junto con los eventos y el grafo. Los objetivos y sus evidencias independientes se desvinculan del chat. La aplicación no deduce decisiones de chats antiguos. [Controles y alcance del borrado](apps/desktop/README.md#conversaciones-y-memoria).

#### M3.9.5 · Aceptación desde la aplicación

- [x] Probar un modelo con dos conexiones, uno sin esfuerzo configurable y dos funciones con el mismo modelo a niveles distintos. Verificar que el selector muestra cada modelo una sola vez, que el esfuerzo llega a la función correcta y que no se cambia de destino sin autorización.
- [x] Con proveedores simulados, cambiar de Directo a Equipo y de proyecto sin mezclar borradores, permisos ni cuotas. Verificar un solo envío por Enter, modo estricto, rechazo de contexto cambiado y espera por reserva sin consumir cuota.
- [x] En un repositorio temporal, descartar solo la parte sin preparar de un archivo parcialmente preparado. Verificar que cancelar o cambiar el archivo durante la revisión impide la escritura.
- [x] Archivar, reiniciar y restaurar. Borrar un hilo con una decisión confirmada, una sugerida y una compartida. Probar selección parcial, cancelación y recuperación tras interrupción. Tras reiniciar, comprobar el grafo, las fuentes y la búsqueda, los adjuntos compartidos y el aislamiento de un segundo proyecto.

**Resultado local.** La [batería de macOS](apps/desktop/README.md#aceptación-m395) verificó el envío único por Enter, la reserva sin llamadas extra, la revisión de adjuntos y el índice parcial. Tras abortar una transacción de borrado en SQLite, la prueba reinició la aplicación, repitió la selección y comprobó los vínculos, el índice de búsqueda y el archivo compartido. Se probaron dos proyectos temporales. Quedan fuera las cuentas reales y la validación en Windows y Linux.

### M4 · Computer Use de Legion

- [x] **M4.1 · Observación local en macOS.** El usuario inicia `/computer` en el hilo activo. Confirmación nativa, autorización de proyecto de un solo uso, ventana independiente de Reloj y comprobación de visibilidad por PID e identificador. Sin entrada, capturas ni modelos.
- [x] **M4.2 · Solicitudes y perfiles.** Selector compacto de Computer Use por proyecto. Desactivado, Pedir aprobación (predeterminado) y Automático con confirmación nativa inicial. El chat directo puede proponer una única comprobación de Reloj mediante `/computer comprobar Reloj`. Legion valida el turno, el proyecto, el hilo, la conexión, el plazo de 60 segundos y la respuesta completa. La tarjeta presenta el modelo y el resultado local. Sin permisos generales ni reanudación de solicitudes al reiniciar.
- [x] **M4.3 · D-002.** `/clock` solicita un permiso independiente para las dos compilaciones de Reloj. El adaptador cooperativo NSAccessibility introduce 65, pulsa Convertir y comprueba `01:5` y `01:05`. Probadas la pérdida de foco, protección de campos, pausa y parada. Sin control general de otras aplicaciones ni generación automática de parches. Captura y envío externo requieren decisiones separadas.
- [x] **M4.4 · D-003.** `/clock-format` verifica el formato de 24 horas tras reabrir Reloj y restaura el valor previo en el perfil de ensayo del proyecto. `restore` recupera una interrupción con autorización nueva. `12` y `24` solicitan guardar la preferencia mediante un permiso distinto. Las modificaciones manuales invalidan la restauración anterior.
#### M4.5 · Aceptación y auditoría conjunta de M3 y M4

- [x] Probar desde la interfaz la reapertura del proyecto, el hilo activo, el rechazo de solicitudes de otra pestaña y la continuidad del chat tras denegar. Verificar que la restauración pendiente sobrevive al reinicio sin ejecutar acciones. Avisar si el perfil es ilegible y conservarlo intacto.
- [x] Probar pausa, parada durante la espera, pérdida de foco, campo protegido, edición manual y resultado ilegible en los controles de Reloj. Verificar que ninguna de esas interrupciones genera una confirmación falsa.
- [x] Completar la [aceptación integrada de macOS](apps/desktop/README.md#aceptación-m45) con las pruebas de contratos de Legion y la batería de M3.
- [x] Contrastar la revisión local con una auditoría independiente del mismo candidato. Las 355 pruebas Rust y cinco fases macOS pasaron. M3 y M4 siguen en pruebas con reservas. El uso diario queda pendiente de las siguientes entregas. La comprobación de Reloj no acredita control de otras aplicaciones.

#### Correcciones tras la revisión conjunta · antes del uso diario

- [x] **M4.5.1 · Objetivos y revocación (H-02, H-06).** Impedir archivar o borrar hilos con objetivos en cola, en ejecución, pausados o pendientes de revisión. Mantener el acceso tras reiniciar. Invalidar la propuesta de Reloj al revocar y exigir que `/computer` se envíe sin contexto adicional tanto en el puente como en el host. Verificado en macOS con agentes simulados. La protección evita nuevas desvinculaciones y no reconstruye vínculos ya borrados.
- [x] **M4.5.2 · Streaming y borradores (H-03, H-05).** Recuperar desde el inicio del turno, detener la respuesta tras reconectar y seleccionar intercambios completos. Vaciar solo la revisión enviada y permitir retirar adjuntos heredados sin perder el texto. Verificado con 520 fragmentos en IPC y tras reiniciar la app de macOS. El contexto conserva el límite de 16 KiB.
- [x] **M4.5.3 · Verificación del propio proyecto (H-01).** Verificación conjunta y sin red en macOS de Rust, Swift con grupos declarados y TypeScript con dependencias locales. Se comprueban los requisitos del laboratorio antes de consultar al asesor. Cargo admite rutas de rustup, probado aquí con Homebrew. En `/goal`, `test:` autoriza una prueba existente y `+` un archivo nuevo en una carpeta existente. Revisión, aprobación y aplicación verificadas desde la app con agentes simulados. [Requisitos y reproducción](apps/desktop/README.md#verificar-daedalus-desde-legion-m453).
- [x] **M4.5.4 · Git y editor (H-04, H-10).** Worktrees enlazados con validación del vínculo, rama en terminal e índices independientes. Tras aplicar un parche se actualizan Git, el árbol y los documentos limpios. Se conservan las ediciones pendientes con aviso. El chat permite comparar y elegir el borrador local o el guardado. Verificado en macOS con dos worktrees, agentes simulados y reinicio.
- [x] **M4.5.5 · Estabilidad y recuperación (H-07 a H-09, H-11 a H-13).** En macOS, Reloj distingue pérdida de foco y parada manual. El chat dispone de un canal adicional para borradores, lectura y cancelación. El controlador sigue serializando las operaciones con permisos, incluida la terminal. Protecciones al cerrar y recuperación de preferencias privadas. Comprobados terminal fallida, 3000 archivos, continuidad de Git entre páginas y guardado de B durante un commit lento en A. El explorador solicita páginas bajo demanda y el host sigue recorriendo el directorio por página. Alias SSH y conflictos del grafo cubiertos por pruebas locales. Las mejoras visuales quedan en M4.6.
- [x] **M4.5.6 · Aceptación integral.** En macOS arm64 pasaron 366 pruebas Rust, incluidos 118 contratos, la verificación conjunta de Rust, Swift y TypeScript y las pruebas gráficas con agentes simulados. Ciclo real en el host empaquetado con DeepSeek y Codex Luna, tres llamadas, un intento y una única aplicación en un proyecto temporal. [Cobertura y límites](apps/desktop/README.md#aceptación-integral-m456). La prueba de uso diario sobre Daedalus queda en M4.6.

<a id="m46"></a>
### M4.6 · Desarrollar Daedalus desde Daedalus

**Primera prioridad tras M4.5.** Resolver los bloqueantes confirmados de la auditoría conjunta y usar la app de macOS para el siguiente cambio real del proyecto. Antes de M5 y de Legion Server, cerrar las carencias que obliguen a volver a un cliente externo. Se pueden seguir utilizando sus agentes desde Legion.

| Modo de trabajo | Qué elige el usuario | Resultado esperado |
|---|---|---|
| Directo | Un modelo y su esfuerzo. | Mantener el hilo con un único agente, sin delegación implícita. |
| Equipo | Coordinador, ejecutores y revisor, con modelo y esfuerzo independientes. | Ver el reparto, las pruebas y la propuesta conjunta. Permitir que el coordinador también ejecute. |
| Autónomo · `/goal` | Objetivo, criterios de éxito, límites de tiempo, rondas y cuota. | Ejecutar y verificar por etapas. Poder detener, reanudar y revisar el parche pendiente. |
| Auditoría · `/audit` | Revisión exacta, alcance, presupuesto y uno o varios auditores independientes. | Consolidar evidencias y discrepancias en un informe privado. Convertir hallazgos en objetivos solo por decisión del usuario. |

<a id="m46-estabilidad"></a>
#### M4.6 · Seis entregas de estabilización

Estas pruebas de cierre se integran en las entregas numeradas. Cada corrección se verifica una vez y su prueba queda en la batería de regresión. Las referencias N corresponden al candidato `c315a695`.

- [x] **M4.6.A · Proyectos y parches pendientes (N-01, recuperación de N-12).** Al cambiar de carpeta con `backup bind` o `move`, Legion verifica el recibo antes de renovar su huella en la misma transacción que revoca aprobaciones. Al reiniciar, una base intacta exige nueva aprobación y un resultado completo se reconoce sin reescribirlo. Ante cambios parciales, «Revisar recuperación» en el hilo permite cerrar el intento con confirmación nativa conservando los archivos. Comprobados el rechazo de confirmaciones antiguas y la aplicación de una segunda propuesta. Un recibo alterado o ya imposible de verificar antes de actualizar permanece bloqueado.
- [x] **M4.6.B · Arranque macOS y transporte (N-02, N-03, N-22).** Probado con el PATH mínimo de Finder y dos proyectos temporales. El registro simulado de una cuenta en A tarda seis segundos. Tras renovar el permiso, la terminal de B conserva el mismo PID. Plazos por operación en Swift y Rust, reconexión con el lanzador activo y liberación del perfil al cerrar. Ver [pruebas de escritorio](apps/desktop/README.md) y [contrato IPC](piloto/IPC.md).
- [x] **M4.6.C · Discovery, dependencias y Git (N-04, N-09, N-10, N-13, N-15, N-17).** [Discovery](piloto/DISCOVERY.md) monta dependencias npm validadas en lectura, omite enlaces ajenos a la copia y admite rutas de frameworks. En `/goal` se puede elegir verificación automática, manual o asistida. El coordinador selecciona extras durante el reparto sin otra llamada. Probada la recuperación de ambos modos nuevos con agentes simulados y el piloto mixto Rust, Python y Node. [Git](piloto/GIT.md) admite estado y diffs ordinarios en un repositorio con puntero LFS y filtros simulados. Bloquea archivos filtrados y configuración incompatible antes de delegar. En macOS, Cargo tardó 13,98 s en frío y 177 ms al repetir dentro del mismo laboratorio. Cada intento empieza aislado, sin caché persistente ni artefactos de otros proyectos.
- [x] **M4.6.D · Diagnóstico y reparación (N-05, N-06, N-08, N-24 → M4.6.1).** [Diagnóstico y reparación](piloto/CICLO.md#diagnostico-m46d) conserva el final de ambos canales y cuenta las pruebas de pytest desde el resumen final. Probados dos fallos sucesivos en un test y la pausa ante el mismo fallo. El plan, las subtareas, el diagnóstico y la reparación pueden corregir respuestas inválidas dentro de los límites, con coincidencia literal, reserva de revisión y conservación del trabajo válido. Verificado el coste tras una pausa de cuota y reinicio con proveedores simulados.
- [x] **M4.6.E · Delegación y revisión (N-07, N-14, N-23 → M4.6.1, .2 y .6).** [Delegación y revisión](piloto/CICLO.md#delegacion-m46e) verificadas con dos tareas dependientes desde el selector de macOS, pausa para revisar el plan y recuperación sin repetir llamadas. Contexto y recuerdos autorizados en ejecución y reparación, resultados de dependencias directas en lectura y revisión ampliada solo para el mismo coordinador. La app explica las restricciones de roles, la política adaptativa y el límite de una tarea simultánea con cuota gestionada.
- [ ] **M4.6.F · Continuidad y aceptación (N-11, resto de N-12, N-16, N-18 a N-21 → M4.6.2, .5, .6 y .7).** Probar borradores con esfuerzo automático, hilos archivados, recuperación de objetivos por proyecto, errores de streaming, reloj y cuotas obsoletas. Verificar actividad, conexión, teclado, terminal y Reloj tras reconectar. Cerrar con el recorrido de uso diario de M4.6.7.

<a id="m46-harness"></a>
#### M4.6 · Legion como orquestador de harnesses

**Punto de partida · recorrido parcial en `c315a695`.** El chat directo, la delegación, las pruebas locales y la recuperación del hilo funcionaron. El revisor rechazó un parche que después pasó TypeScript en una copia aislada. El resumen de pruebas identificaba la comprobación de tipos como un paso auxiliar de Node. Se agotó el presupuesto antes de la reparación. Una implementación alternativa se confirmó desde Git de Daedalus. Aún hubo que salir de la app para investigar, corregir y verificar.

- [x] Mostrar Directo o Equipo en el selector compacto, identificar los tres roles en el detalle y evitar el indicador `+2` si faltan modelos. Conservar el borrador al cambiar de modo. Indicar cuándo faltan datos del gestor de cuotas.
- [ ] Completar el recorrido autónomo con una propuesta real revisada, autorizada y aplicada desde la app. Mantener M4.5.6 como respaldo hasta verificar la continuidad.

Un *harness* administra la sesión del modelo y el ciclo de herramientas. Cada participante puede trabajar por una ruta distinta. Directo y Equipo determinan quién participa. Chat, `/goal` y `/audit` determinan el flujo. El modelo y el esfuerzo se eligen por función. Legion propone una ruta compatible y explica sus límites antes de iniciar trabajo.

| Ruta | Uso | Quién controla las herramientas |
|---|---|---|
| Controlada · disponible | Cambios acotados, presupuestos estrictos o modelos de texto. | El agente propone sustituciones sobre archivos seleccionados. Legion verifica el parche y controla su aplicación. |
| Nativa · prevista | Investigar referencias, ejecutar pruebas y mantener sesiones en un agente instalado. | El harness del proveedor conserva sus herramientas compatibles con la política efectiva. Legion supervisa alcance, presupuesto y resultado. |
| API con herramientas · experimental | Modelos locales o remotos que admitan llamadas estructuradas. | Un ejecutor de Legion conduce la conversación con el modelo. El host valida cada operación sobre el laboratorio. El adaptador de texto sigue disponible. |

**Responsabilidad común.** El host conserva la cola, la escritura de SQLite, la identidad de cada proyecto, las decisiones del grafo, las autorizaciones y el resultado final. Cada tarea tiene un único responsable del reparto. Si el coordinador también ejecuta, usa permisos de ejecutor en un turno separado. La delegación interna requiere habilitación explícita y control demostrable sobre los hijos, su cancelación y su presupuesto. Un worktree separa cambios de Git, pero por sí solo no restringe procesos, archivos externos ni red. Ante una restricción que el agente no pueda cumplir, ofrecer otra ruta y pedir una decisión. Nunca cambiar de cuenta, de destino de datos o de suscripción a API de pago en silencio.

<a id="model-discovery"></a>
#### Model Discovery · requisito de la primera alpha local

- [ ] **M4.6.2a · Descubrir los modelos de cada conexión.** Integrar el catálogo en el contrato de M4.6.2 y en el selector de M3.9.1 antes de la aceptación de M4.6.7. Al conectar una cuenta, poder elegir un modelo en Directo o por función en Equipo sin escribir su ID. Mantener el alta manual en ajustes para servidores personalizados o versiones sin listado.

**Contrato de Legion.** El host consulta el adaptador de la instancia elegida. Exponer por IPC la lectura del catálogo y su actualización cancelable. Identificar cada entrada por proyecto, instancia, perfil de cuenta, destino, proveedor interno e ID nativo. Conservar nombre visible, alias, modelo predeterminado, variantes, esfuerzos y capacidades declaradas, con origen, versión y fecha. Separar lo anunciado por el harness, el acceso confirmado por la cuenta y la cuota disponible. Un dato ausente queda desconocido. No inferir el plan por el nombre ni enviar prompts para comprobar acceso.

| Conexión | Consulta que se debe validar por versión | Límite |
|---|---|---|
| OpenCode, incluido Go | [API del harness](https://opencode.ai/docs/build/api) del proyecto. Consultar `model.list`, `provider.list` y el modelo predeterminado si está disponible. | La ruta `GET /api/model` es experimental. Detectar soporte, distinguir proveedores conectados y preservar variantes. Una primera respuesta parcial no debe borrar el catálogo. |
| Codex | [App Server](https://developers.openai.com/codex/app-server/) por stdio, `model/list` hasta agotar `nextCursor`. | Respetar visibilidad, modelo predeterminado y esfuerzos anunciados por la instancia. |
| Claude Code | Evaluar [Agent SDK](https://code.claude.com/docs/en/agent-sdk/typescript), `supportedModels()` y `supportedEffortLevels` opcional con el mismo perfil. | Usar solo si se puede consultar sin iniciar un turno de inferencia. Mantener alias y distinguir la suscripción de una clave API. |
| Antigravity | [CLI](https://antigravity.google/docs/cli/reference/) con `agy models`. Aprovechar opciones de sesión ACP cuando existan. | Validar formato por versión. Enumerar modelos no habilita por sí solo el uso en Equipo ni confirma esfuerzos. |
| Ollama opcional | [Listado](https://docs.ollama.com/api/tags) en `/api/tags` y detalles bajo demanda en `/api/show` del destino configurado. | No descargar ni cargar pesos. Distinguir modelos locales y remotos cuando se indique. |
| API compatible | [Listado de modelos](https://developers.openai.com/api/reference/resources/models/methods/list) con `GET /models` relativo a la URL base configurada. | Un ID no garantiza chat, herramientas ni razonamiento. Admitir servidores sin listado. |

- [ ] **Actualización y privacidad.** Mostrar la última lectura local de inmediato, agrupar consultas concurrentes y actualizar al conectar, cambiar de versión o pulsar Actualizar. Respetar permisos de red, plazos y `Retry-After`. Aislar la caché por identidad y destino, descartar respuestas de perfiles anteriores y no guardar credenciales. Ante un fallo temporal, indicar la antigüedad sin perder favoritos ni bloquear otros proyectos. No consultar destinos sin configurar.
- [ ] **Selector.** Conservar la barra compacta y ofrecer búsqueda, favoritos y recientes. Mostrar el nombre del modelo y distinguir conexiones homónimas con su alias cuando haga falta. Mostrar el proveedor en cuotas y ajustes. Ofrecer por función solo opciones compatibles con el modelo y la ruta real de ejecución. Si desaparece una selección, conservar la referencia y pedir sustitución antes del envío. Nunca cambiar de cuenta o coste en silencio.
- [ ] **Aceptación previa a la alpha.** Probar con dos cuentas del mismo harness, IDs coincidentes, paginación, niveles distintos por función, catálogo parcial, modelo retirado, cambio de cuenta durante una lectura, 429 y reinicio sin conexión. Verificar que el ID y la variante llegan al ejecutor correcto, que se conserva la configuración manual y que abrir el selector genera cero turnos de inferencia. Validar en macOS una conexión real autorizada sin enviar mensajes.

#### Entregas y criterios de aceptación

- [ ] **M4.6.1 · Evidencias y revisión.** Registrar por comprobación el tipo, alcance, huella de base y parche, resultado, duración, pruebas ejecutadas y omisiones. Mostrar en la app y al revisor qué pasó, por ejemplo `tsc --noEmit`, compilación y prueba de rutas, sin enviar registros privados. Distinguir aprobación, defecto concreto y evidencia insuficiente. Conservar el diff rechazado para inspección, permitir repetir una comprobación local y mostrar el motivo de parada. Una discrepancia nunca autoriza la aplicación. Reproducir el caso del selector con un revisor simulado y distinguir el tipado correcto de la cobertura gráfica pendiente.
  - **Resultado comprobado.** Construir el estado final a partir de las operaciones confirmadas por el host. Distinguir parche propuesto, aplicado y verificado. Si el agente afirma que ejecutó una prueba concreta, exigir evidencia de esa prueba sobre la misma revisión. Simular una respuesta que anuncia éxito tras una cancelación o una prueba omitida. La interfaz debe mostrar lo pendiente aunque el texto del agente diga lo contrario, sin consultar otro modelo.
  - **Recuperación por subtarea.** Guardar cada entrega válida antes de cerrar el grupo. Si falla el formato del informe, conservar por separado los artefactos identificables y marcar el informe como pendiente de validación. Comprobar la base, el alcance y las pruebas antes de reutilizar un cambio. Si la única salida es un parche ilegible, no deducir ediciones del texto libre. Simular dos ejecutores, uno con entrega válida y otro con JSON truncado. Tras reiniciar, recuperar el primero sin volver a llamarlo y ofrecer corregir solo la entrega incompleta dentro del presupuesto.
- [ ] **M4.6.2 · Sesiones, capacidades y consumo.** Extender el contrato negociado por versión, instancia, modelo y permisos. Distinguir reconstruir un hilo de reanudar una sesión nativa. Separar turnos, peticiones, herramientas, tokens, coste y ventanas compartidas por cuenta. Por cada petición, separar tokens comunicados por el proveedor, estimaciones locales identificadas y datos desconocidos. Conciliar una lectura tardía con la misma petición sin sumar dos veces. Registrar origen y antigüedad. Probar una respuesta sin métricas seguida de una lectura real. Los tokens reutilizados de la entrada no se suman otra vez al total ni se convierten en ahorro sin una tarifa conocida. Avisar si el presupuesto solo cubre el camino normal. En el ciclo actual de una subtarea, tres llamadas cubren plan, ejecución y revisión. Reparar tras un rechazo requiere otras tres. Si un tope estricto no se puede medir, impedir esa ruta. Probar desconexión, respuesta tardía, cancelación y caída después del envío con trazas sintéticas. Reconciliar un resultado incierto antes de repetir una operación.
  - **Permisos en espera.** Extender la comprobación de vigencia a las herramientas encoladas. Revocar o dejar caducar el permiso entre la petición y la ejecución debe impedir el efecto. Al reanudar, conservar la decisión como antecedente sin reutilizar una aprobación de un solo uso.
  - **Entrega al coordinador.** Versionar un resumen por subtarea con identidad e intento, revisión base, estado de ejecución, validez del informe, cambios propuestos, referencias a verificaciones y pendientes. El host confirma los efectos observados. El coordinador recibe el resumen y puede solicitar detalles autorizados sin incorporar toda la conversación del hijo. Probar que una entrega duplicada se contabiliza una sola vez y que una respuesta tardía de un intento anterior no sustituye el resultado vigente.
- [ ] **M4.6.3 · OpenCode nativo.** Probar [ACP](https://opencode.ai/docs/acp/) por entrada y salida estándar con la instalación local. Validar autenticación, modelo, esfuerzo, permisos, interrupción y recuperación por versión. En una copia aislada, localizar una referencia fuera de los editables, pedir autorización de lectura cuando corresponda, modificar solo el alcance concedido y ejecutar una prueba. Verificar que detener o reabrir no duplica el turno. Si ACP carece de una función imprescindible, evaluar el adaptador específico.
- [ ] **M4.6.4 · Ejecutor para API.** Probar `oi-kit` como dependencia opcional de Rust, fijada y aislada detrás de un contrato propio. Está en alpha. El prototipo debe poder retirarse sin migrar SQLite, cambiar el protocolo público ni exigir la instalación de un agente externo. Empezar con un proveedor simulado y comparar después con Qwen servido en un entorno propio como Strata, si está disponible y autorizado. Decidir la adopción con el [ensayo comparativo](#m46-ensayo).
  - **Estabilidad del catálogo.** Mantener el orden y la representación de los esquemas de herramientas mientras coincidan modelo, versión, perfil y permisos. Colocar los datos variables después del prefijo estable cuando el protocolo lo permita. Una revocación retira la herramienta en la siguiente petición y bloquea incluso una invocación ya en tránsito. Medir con dos turnos consecutivos el prefijo común y, si el servidor los comunica, los tokens reutilizados. La coincidencia del texto por sí sola no demuestra un acierto de caché.
  - **Repetición sin progreso.** Extender la detección de estancamiento a las operaciones dentro de un turno. Si se repiten herramienta, argumentos equivalentes, fallo y estado del recurso, evitar una nueva ejecución idéntica. Permitir una corrección dentro del presupuesto si cambia la causa o la entrada. Si persiste el bloqueo, devolver un resumen local de lo completado y lo pendiente. Probar argumentos reordenados, un archivo corregido entre intentos y una escritura de resultado incierto que exige reconciliación.
  - **Consultas agrupadas.** Permitir que el modelo solicite en un turno una secuencia limitada de operaciones de lectura del catálogo. Por ejemplo, buscar un símbolo, leer las coincidencias por rangos y devolver solo las líneas pertinentes con sus fuentes. Validar cada paso, limitar archivos, bytes y tiempo acumulados, y detenerse ante revocación o cancelación. Conservar el estado de cada paso y señalar resultados parciales. Excluir scripts arbitrarios y escrituras. Comparar con las llamadas separadas sobre el mismo repositorio y medir peticiones al modelo, volumen de contexto y exactitud de las referencias.
- [ ] **M4.6.5 · Codex nativo y continuidad.** Evaluar sesiones de Codex mediante su servidor de aplicación. Probar dos proyectos, cancelación, cambio de modelo, permisos pendientes y reinicio sin duplicar trabajo. Conservar el ejecutor efímero actual. Extender los mismos contratos a Claude Code cuando haya acceso y a otros agentes según las capacidades verificadas. Detectar un lanzador no acredita delegación.
- [ ] **M4.6.6 · Interfaz de agentes.** Mantener el chat como vista principal y el selector plegable. Recordar modo, modelo y esfuerzo por función y proyecto al reiniciar. Preservar el borrador ante opciones incompatibles. Cambiar de selección no inicia trabajo ni amplía permisos. Mostrar proveedor y cuenta en Cuotas y al resolver ambigüedades. Añadir una fila de actividad desplegable con responsable, etapa, tareas, hijos nativos, paralelismo efectivo y consumo. Priorizar solicitudes de aprobación y permitir encolar, redirigir o detener solo si el adaptador lo admite. Verificar en ventanas pequeñas y amplias.
- [ ] **M4.6.7 · Auditoría y uso diario.** Exigir la aceptación de [Model Discovery](#model-discovery) para la primera alpha local. Integrar [`/audit`](#modo-auditoria) con cobertura, consumo, omisiones e informe privado independiente. Abrir el propio repositorio en una rama desde la versión conservada, concretar el cambio en Directo y lanzar `/goal` con Equipo. Revisar, autorizar y aplicar, compilar el candidato por separado, probar y auditar la revisión final. Repetir tras cada corrección. Preparar solo los archivos elegidos y crear el commit local desde Git. Publicar requiere otra decisión. Reiniciar, recuperar hilo, objetivo y evidencias sin repetir llamadas y comprobar la nueva compilación. Si falla, volver a la anterior sin perder trabajo. Registrar y resolver cualquier paso que obligue a salir de Daedalus.

<a id="m46-ensayo"></a>
#### Ensayo comparativo y extensibilidad

**Herramientas iniciales por API.** Listar una carpeta, buscar texto, leer por rangos, proponer un parche sobre una base conocida, solicitar pruebas de Project Discovery y consultar el diff. Validar argumentos completos, identidad, permisos, rutas, tamaños y presupuesto en cada acción. Entregar solo el resultado necesario y decisiones vigentes del grafo con su procedencia. Asociar cada respuesta al identificador de su llamada. No ejecutar argumentos parciales ni habilitar terminal arbitraria, publicación o Computer Use por defecto. Un solo componente gestiona los reintentos. Mantener el modelo local cargado durante el turno y liberarlo según la política del proyecto.

**Comparación reproducible.** Probar primero sin red ni credenciales. Para ensayos reales acordar un presupuesto explícito. Comparar las rutas controlada, nativa y API con el mismo modelo, versión, contexto, permisos, base Git y esfuerzo cuando sea posible. Registrar diferencias que impidan una comparación directa. Usar el caso del selector, un cambio de firma entre archivos, tareas con dependencias, una prueba fallida, un modelo sin herramientas y una caída con una solicitud en curso. Medir éxito con pruebas independientes, intervención humana, llamadas, coste por tarea aceptada incluidos los fallos, latencia, memoria y coste de distribución en cada plataforma. Conservar los resultados localmente, sin telemetría.

**Criterio de adopción.** Descartar rutas con escrituras fuera de alcance, pérdida de ediciones, envíos ocultos, repetición de efectos o permisos imposibles de exigir. Si `oi-kit` no aporta una ventaja medible o exige otra cola persistente, mantener el contrato de Legion y evaluar un ciclo mínimo propio. La primera alpha local debe poder funcionar sin un servicio remoto obligatorio ni un harness concreto.

**Contexto por destino · M4.6.2 y M4.6.4.** Al delegar o cambiar de modelo, calcular el espacio disponible descontando instrucciones, herramientas y reserva de salida. Preparar una vista acotada del historial sin modificar el original. Conservar objetivo, criterios de aceptación, decisiones vigentes con procedencia, tareas pendientes y pares de llamada y resultado. Recortar primero las salidas extensas y permitir recuperar fragmentos autorizados por rango. Si falta espacio para lo imprescindible, detener el envío y explicar qué falta. Probar el relevo a un modelo con una ventana menor y el regreso al inicial sin perder evidencia, duplicar operaciones ni ampliar permisos.

**Coste de integración.** Comparar el ejecutor integrado en Rust con un agente externo vía ACP. Medir el coste del proceso adicional y comprobar que ambos respetan los permisos de Legion sin imponer dependencias adicionales al uso básico.

**Extensibilidad futura.** Diseñar contratos versionados para proveedores, herramientas, memoria y verificadores. Declarar capacidades y permisos mínimos, permitir desactivar cada extensión y probar compatibilidad y cancelación. Instalar un plugin no concede acceso automático a credenciales, grafo, red ni escritorio. Antes de redistribuir código, revisar licencias, avisos y dependencias de la versión elegida. El sistema público de plugins queda fuera de los requisitos de M4.6.

## 3. Qué hace cada pieza

| Pieza | Responsabilidad |
|---|---|
| **Daedalus** | Presenta el chat, recoge decisiones del usuario y muestra archivos, Git, terminal y resultados. Conserva el hilo al cambiar de vista. |
| **Coordinador intercambiable** | Un agente externo como OpenCode o el propio ciclo de herramientas de Legion con un modelo compatible. Interpreta el objetivo, propone un ejecutor y revisa las evidencias. Legion valida cada acción. |
| **Adaptadores de modelos** | Traducen mensajes y resultados de herramientas entre el formato común de Legion y cada API o servicio local. Las peculiaridades de un proveedor terminan en su adaptador. |
| **Memoria de Legion** | Conserva el conocimiento del proyecto, relaciona decisiones con evidencias y selecciona el contexto que el usuario autoriza a compartir. |
| **Legion** | Comprueba alcance y permisos, registra la tarea, supervisa procesos, administra Git, ejecuta pruebas y conserva evidencias. Puede funcionar desde terminal antes de que exista la interfaz. |
| **Ejecutores** | OpenCode, Codex, Claude Code, Antigravity y cualquier otro adaptador apto. Cada uno recibe el encargo, los archivos necesarios y los límites. Las herramientas oficiales conservan su propio inicio de sesión. |
| **Computer Use de Legion** | Observa y actúa sobre una aplicación autorizada. Ofrece las mismas operaciones a agentes compatibles, con adaptadores por sistema. Un modelo con visión puede interpretar imágenes si el usuario lo permite. |

La aplicación, la cola y el historial se mantienen en el equipo. El uso de un proveedor externo puede enviarle texto, código o capturas. Antes de delegar se indica qué proveedor participa y qué puede recibir. Ollama es opcional y directo. Esta versión se ejecuta sin infraestructura remota ni otros proyectos del usuario.

### Comunicación local

```text
Daedalus macOS      Daedalus Windows      Daedalus Linux      CLI de desarrollo
       └────────────────────┴────────────────────┴───────────────────┘
                                │
             Comandos, resultados y eventos versionados
                                │
                         Legion · Rust
                    ┌───────────┴────────────┐
            Estado del proyecto         Coordinación
              SQLite y grafo          ┌──────┴────────┐
              Git y terminal       Agente MCP    Modelo por API
              Computer Use         opcional      local o externa
                    └───────────┬────────────┘
                  Herramientas sujetas a permisos
                   Ejecutores y pruebas de Legion
```

- **Un propietario de la cola.** El cliente arranca un proceso local de Legion bajo la cuenta del usuario. La CLI negocia las capacidades del host para gestionar objetivos, memoria y ajustes. El motor controla la base de datos, los bloqueos y los procesos hijos. Evitar lanzar dos propietarios para el mismo perfil.
- **Canal privado.** En macOS ya se usa un socket Unix privado. Se prevé validar el mismo transporte en Linux y usar tuberías con nombre en Windows. Los clientes negocian versión y capacidades antes de escribir. No hay un puerto HTTP de la aplicación.
- **Coordinador externo opcional.** Si se elige la CLI de OpenCode como coordinador, esta inicia el puente de Legion mediante [entrada y salida estándar](https://opencode.ai/docs/mcp-servers/). El puente valida la identidad de sesión y reenvía solicitudes acotadas al motor. No hereda los permisos del cliente de escritorio. Los ejecutores no reciben capacidad de delegación recursiva.
- **Coordinación directa.** El motor también puede entregar el contexto a un modelo por API, validar sus llamadas a herramientas y devolverle resultados. Este camino funciona sin OpenCode ni un servidor MCP externo. Ambos caminos utilizan las mismas políticas y el mismo registro de operaciones.
- **Historial.** Cada evento lleva proyecto, hilo, tarea si existe, número de secuencia y hora. La interfaz reanuda desde el último evento leído. El motor guarda el resultado antes de devolvérselo a la sesión original. Si la sesión del proveedor caduca, quedan el hilo local y las evidencias para retomarlo.
- **Separación de permisos.** Las decisiones de aprobar, aplicar un parche, crear un commit o publicar pertenecen al cliente del usuario. Un modelo no puede tomarlas a través del puente ni pulsarlas mediante Computer Use.

### Legion Server · Homelab opcional tras M4.6 y la primera alpha local

**El escritorio es autónomo.** No se requiere montar un servidor, tener un nodo encendido, crear una cuenta de Daedalus ni instalar Docker, Kubernetes o K3s. Con la opción remota desactivada, el cliente no busca servidores ni abre puertos de red. El auxiliar local se cierra con la aplicación según las reglas de D-017.

Un desarrollador con un nodo propio 24/7 podrá instalar Legion Server por separado y abrir desde una misma ventana proyectos locales y proyectos alojados en ese nodo. Cada pestaña identifica el motor y la ruta. El servidor conserva en almacenamiento persistente el repositorio, la base SQLite, los hilos, el grafo, las propuestas y la cola. Ejecuta las tareas autorizadas aunque se apague el portátil. Al reconectar, el cliente lee desde la última secuencia confirmada. Si el nodo se desconecta, se indica el estado y se evita repetir tareas en local.

#### Legion Local y Legion Server · instancias independientes

El mismo motor Rust podrá ejecutarse simultáneamente en el equipo y en el nodo. Cada instancia tendrá identidad persistente, procesos, perfil, SQLite, cola, copia Git, agentes, credenciales y permisos propios. Cada perfil conservará un único propietario de SQLite. El gestor de conexiones de Daedalus mostrará por pestaña el modo del proyecto, la instancia que ejecutará la acción, la ruta y el estado de conexión.

| Modo por proyecto | Ejecución y datos | Si se pierde la conexión al nodo |
|---|---|---|
| Local (predeterminado) | Legion Local gestiona código, memoria y tareas en el equipo. | El proyecto sigue operativo con los proveedores disponibles. |
| Servidor | Legion Server gestiona el proyecto. El escritorio actúa como cliente. | El nodo puede seguir ejecutando tareas. El cliente espera la reconexión sin iniciar una copia local. |
| Híbrido (posterior a v1) | El servidor mantiene la referencia principal. Legion Local dispone de réplica cifrada y copia Git independiente. | Se puede iniciar trabajo nuevo en una rama local y reconciliarlo después. |

El modo determina dónde se trabaja y se combina con Directo, Equipo, Autónomo o Auditoría. Cambiarlo requiere una transición explícita y verificada. Cambiar de pestaña o perder conexión nunca transfiere tareas ni permisos.

**Trabajo simultáneo.** Conservar el UUID del proyecto entre réplicas. Cada tarea tiene un UUID global y una única instancia propietaria. Solo esa instancia puede ejecutarla y confirmar su estado. Registrar la última secuencia por instancia y proyecto. Si se desconoce el resultado remoto, consultar al propietario al reconectar antes de decidir cómo continuar. Separar las ramas de trabajo y mostrar los conflictos de código y memoria por separado.

#### Compatibilidad entre versiones · extensión prevista de D-017

- Al conectar y reconectar, mostrar la versión de cada motor y negociar con cada instancia la versión de protocolo y las capacidades comunes antes de escribir. Versiones distintas de Legion pueden interoperar si comparten el contrato necesario.
- Sin protocolo común, rechazar solo la conexión afectada e indicar qué componente debe actualizarse. Si falta una capacidad, desactivar únicamente las operaciones que la requieran. Mantener disponibles los demás proyectos.
- Antes de migrar o sincronizar, verificar también la compatibilidad del formato de exportación o de los cambios en ambos extremos. Si no hay formato común, conservar la cola y la última secuencia confirmada, sin aplicar cambios parciales ni descartar campos. Cada motor gestiona sus propias migraciones SQLite.

**Aceptación.** Ejecutar dos versiones distintas con contrato común y tareas independientes sobre el mismo proyecto. Comprobar que una reconexión no duplica ejecuciones. Repetir con una capacidad ausente, un protocolo incompatible y un formato de sincronización incompatible. Verificar que Local sigue operativo y que los pendientes se sincronizan una sola vez tras actualizar. Para retirar el nodo, ensayar la vuelta a Local desde una exportación completa verificada de código y memoria. Si solo existe una copia anterior, indicar su fecha y los datos que no se han podido recuperar.

#### Hoja de ruta remota · pendiente

1. **Migrar primero la memoria local al servidor.** Tras emparejar el nodo, detener nuevas escrituras del proyecto y crear una copia cifrada y verificada con D-015. Mostrar inventario y exclusiones. Importar en un espacio temporal, conservar UUID, hilos, decisiones, relaciones y fuentes, reconstruir índices y comparar con el manifiesto. Vincular el repositorio por separado y comprobar la revisión de Git. Si el UUID ya existe, detenerse sin sobrescribir. Cambiar el propietario al servidor solo tras confirmación y verificación. Conservar la copia local de recuperación sin ejecución activa. Ante un corte, consultar el estado de la migración por ID antes de reintentar o reactivar el origen. Nunca trasladar secretos, permisos vivos o tareas en ejecución.
2. **Añadir trabajo híbrido opcional por proyecto.** Preparar una réplica local cifrada antes de desconectar. Mostrar última sincronización, pendientes y conflictos. Sin conexión al nodo, consultar memoria disponible, guardar borradores y añadir notas o decisiones provisionales. Con copia Git local y herramientas disponibles, permitir trabajo explícito en una rama local. El servidor puede seguir trabajando. Nunca asumir que se detuvo ni relanzar sus objetivos en el portátil.
3. **Reconciliar al reconectar.** Sincronizar cambios lógicos, sin compartir el fichero SQLite. Mantener una cola local persistente con UUID de operación, dispositivo y revisión base. Recuperar cambios desde la última secuencia confirmada, validar permisos vigentes y deduplicar reenvíos. Integrar adiciones independientes, conservar marcas de borrado y pedir resolución ante ediciones incompatibles o borrado concurrente. Sincronizar el código mediante Git. No reproducir aprobaciones, comandos, publicaciones ni acciones de escritorio desde la cola.

**Aceptación remota.** Interrumpir una migración y retomarla sin pérdida ni doble propietario. Desconectar un portátil, editar la misma decisión en ambos lados, borrar un hilo, reiniciar y reconectar dos veces. Verificar que ambas réplicas convergen tras resolver el conflicto, sin resucitar el hilo, duplicar tareas ni perder decisiones independientes. Probar también un dispositivo revocado. Mantener copias recuperables independientes de la sincronización.

<a id="legion-server-mcp"></a>
#### Conector MCP de Legion Server · después de la primera alpha local

**Objetivo.** Permitir que Hermes Agent y cualquier otro cliente compatible con Model Context Protocol (MCP) gestionen el trabajo de Daedalus en el nodo 24/7, incluso con el escritorio cerrado. El conector será opcional, estará desactivado por defecto y se habilitará por proyecto en Legion Server cuando estén disponibles la autenticación remota y la gestión de proyectos del nodo. Legion Local seguirá funcionando sin abrir puertos. El puente local de coordinación conserva su función independiente.

**Flujo previsto.** Desde Hermes, pedir que se continúe un objetivo de un proyecto alojado en el servidor. El conector devuelve el identificador de la tarea, permite seguir las pruebas y comunica cuándo hay una propuesta pendiente. Al abrir Daedalus, el usuario encuentra el mismo hilo, las evidencias y el diff para decidir.

| Capacidad autorizada | Operaciones previstas |
|---|---|
| Consulta | Enumerar solo los proyectos accesibles, abrir hilos, consultar tareas, modelos disponibles, cuotas, estado de Git y diferencias. Leer archivos y memoria únicamente con permiso de lectura para ese contenido. |
| Trabajo | Crear o continuar conversaciones, iniciar `/goal` o `/audit`, delegar en un equipo permitido y ejecutar verificaciones autorizadas dentro del presupuesto del proyecto. |
| Seguimiento y control | Recuperar eventos desde el último cursor, consultar resultados y motivos de parada, pausar, reanudar o cancelar tareas y solicitar revisión humana. |

- **Un único motor.** Traducir las herramientas MCP a operaciones del host existente. Reutilizar su cola, historial, permisos y contabilidad. Identificar instancia, proyecto, hilo y tarea. Deduplicar peticiones que inicien trabajo y consultar al propietario tras una desconexión. En modo híbrido el conector actúa solo sobre la copia del servidor.
- **Acceso revocable.** Autenticar cada cliente y limitarlo por proyecto y operación. Empezar en solo lectura. Revalidar permisos antes de cada efecto y registrar qué cliente lo solicitó. Mostrar y revocar conexiones desde `/mcp`. No entregar credenciales del nodo ni acceso al escritorio del usuario.
- **Decisión humana.** El agente puede presentar una propuesta y pedir aprobación. Aprobar, aplicar, crear un commit y publicar siguen siendo decisiones separadas del usuario desde un cliente autorizado. Una respuesta del agente nunca concede permisos ni eleva el presupuesto.

**Aceptación.** Con el escritorio cerrado, iniciar un objetivo desde Hermes y repetir la misma petición tras un corte. Comprobar una sola ejecución y un solo cargo. Recuperar el hilo y las pruebas desde otro cliente MCP autorizado y desde Daedalus. Verificar que un proyecto ajeno queda oculto, que la revocación impide nuevas operaciones y que la propuesta sigue sin aplicar hasta la decisión humana. Repetir con el conector desactivado y comprobar que el uso local sigue intacto.

#### Equipo de contingencia local · después de Legion Server v1

Función opcional del modo híbrido, desactivada por defecto. Permite seguir desarrollando sin conexión al servidor ni a Internet.

- **Preparación por proyecto.** Elegir un modelo o un equipo con roles y esfuerzos independientes. Verificar que la réplica, el repositorio, los modelos y las herramientas necesarias están disponibles en el dispositivo. Admitir Ollama, llama.cpp o una API compatible servida en el propio equipo.
- **Activación.** Ofrecer cambio manual o automático si el usuario lo configuró previamente. Mostrar el equipo activo y limitarlo a trabajo nuevo en una rama local. Si falta un recurso, pausar la tarea afectada y explicar qué falta. No recurrir a proveedores externos ni retomar objetivos remotos de estado incierto.
- **Trabajo sin conexión.** Guardar en la réplica cifrada las conversaciones, borradores, objetivos locales, decisiones del grafo con sus fuentes, propuestas, informes y resultados de pruebas. Identificar el dispositivo y la revisión del código sobre la que se trabajó.
- **Al volver.** Aplicar la reconciliación anterior a los registros autorizados, incluidos los resultados de objetivos ya ejecutados. Mostrar qué se sincronizó, qué queda pendiente y qué requiere resolución. Conservar los cambios de código en su rama Git hasta que el usuario autorice integrarlos o publicarlos. Mantener el equipo local para las tareas en curso.

**Aceptación.** Con el nodo e Internet inaccesibles, completar un objetivo con un modelo del portátil, ejecutar pruebas y reiniciar la app. Reconectar dos veces con una decisión modificada también en el servidor. Comprobar que se conserva el trabajo, se solicita resolver el conflicto y cada resultado aparece una sola vez, sin repetir llamadas, ejecutar de nuevo el objetivo ni publicar la rama.

#### Condiciones de despliegue

- **Despliegue voluntario.** Prever binario Linux, Docker Compose y, para quien ya use Kubernetes o K3s, un chart de Helm con volumen persistente y un único propietario activo por perfil. El núcleo Rust no depende del orquestador de contenedores. Una copia de D-015 en otro soporte sigue siendo necesaria para recuperarse de un fallo del disco.
- **Límite de confianza.** Antes del primer transporte remoto, exigir emparejamiento explícito, autenticación revocable, cifrado, permisos por dispositivo y proyecto, y aislamiento de los agentes. Priorizar una red privada o VPN. No reenviar credenciales de escritorio al servidor. El servidor no puede concederse acceso al Finder, la pantalla, la terminal local o Computer Use del cliente. El control de Git se refiere al repositorio del motor seleccionado.
- **Requisitos para autonomía 24/7.** Validar D-017.1, D-018, D-020, D-021, D-022 y recuperación de D-015. Probar desconexión del portátil, reinicio del nodo, agotamiento de cuota y reconexión desde un segundo dispositivo. Ningún efecto incierto se repite y la propuesta espera aprobación. Android y la integración futura con Kairos quedan fuera de la alpha local.

### Instalación y ciclo de vida de Legion · D-017

**Decisión de producto.** Daedalus incluirá el ejecutable de Legion en el mismo paquete. Se instalarán, actualizarán y desinstalarán juntos. El usuario podrá arrancar el motor sin instalar Rust, Node, Python, Docker ni K3S. Los agentes externos y las herramientas que requiera cada proyecto conservarán sus propios requisitos. Los desarrolladores podrán seguir compilando Legion y usando la CLI por separado.

| Plataforma | Distribución prevista |
|---|---|
| macOS | Ejecutable auxiliar dentro de `Daedalus.app/Contents/Helpers/`, incluido en la firma y la notarización. |
| Windows | `legion.exe` incluido en el mismo paquete MSIX que el cliente. |
| Linux | Binario privado del paquete de Daedalus. La distribución y el formato de referencia siguen pendientes. |

1. Al abrir la aplicación, buscar el proceso del perfil y conectar con él o arrancar el auxiliar incluido. Ejecutarlo con la cuenta del usuario, sin elevar privilegios, registrar un servicio permanente ni abrir puertos de red. Dos aperturas simultáneas deben acabar con un solo propietario de la cola.
2. Compartir ese proceso entre proyectos y ventanas del perfil. Mantener separados los hilos, permisos, tareas y datos de cada proyecto. Cerrar una pestaña conserva las demás.
3. Al salir del último cliente, detener Legion si no hay trabajo activo. Si lo hay, ofrecer detenerlo, cancelar la salida o dejarlo en segundo plano con acceso a Detener. En ese último caso, finalizar el proceso cuando termine el trabajo. Una propuesta pendiente de aprobación puede guardarse en disco sin mantener el proceso vivo.
4. Si el motor falla, permitir que el cliente lo reinicie, recupere el estado confirmado y marque las operaciones inciertas para revisión. Nunca repetir efectos externos ni renovar permisos automáticamente.
5. Antes de actualizar, resolver el trabajo activo y cerrar el auxiliar anterior. Comprobar la compatibilidad del protocolo antes de escribir. Al desinstalar, retirar el ejecutable sin borrar automáticamente proyectos, memoria ni copias.

### Estructura objetivo del repositorio

```text
daedalus/
├── README.md                    Principios del proyecto y prueba de la cabra
├── PLAN.md                      Decisiones, fases y aceptación
├── COMPUTER_USE.md              Permisos, pruebas y límites
├── Mapa.html                    Maqueta para revisar el diseño
├── Interfaz-macOS.png           Vista de referencia
├── Editor.png                   Edición temporal desde Archivos
├── Objetivo.png                 Objetivo activo de ejemplo
├── Comandos.png                 Menú del compositor
├── Git.png                      Comparación dentro de Git junto al chat
├── Equipo.png                   Reparto con la cabra y contexto del grafo
├── Prueba-ventana.png           Ejemplo de resultado en el chat
├── Cargo.toml                   Workspace del motor y herramientas
├── Cargo.lock
├── crates/
│   ├── legion/                  Tareas, sesiones, políticas, SQLite y eventos
│   │   ├── migrations/
│   │   └── src/
│   │       ├── goals/           Objetivos, límites, evidencia y reanudación
│   │       ├── commands/        Registro y resolución de comandos por contexto
│   │       ├── orchestration/   Equipos, roles, participación y relevos
│   │       ├── providers/       Contrato de modelos, capacidades y adaptadores
│   │       ├── agents/          Adaptadores de CLI y agentes externos
│   │       ├── memory/          Grafo, procedencia, búsqueda y contexto
│   │       ├── workspace/       Proyectos, documentos, Git, worktrees y parches
│   │       ├── terminal/        Sesiones PTY o ConPTY del usuario
│   │       └── testing/         Comandos, reintentos y evidencias
│   ├── legion-protocol/         Mensajes tipados y compatibilidad entre versiones
│   ├── legion-host/             Proceso local e IPC de cada sistema
│   ├── legion-cli/              Diagnóstico, piloto y puente MCP
│   └── legion-computer-use/     Sesiones, observaciones y acciones
│       └── src/                 common/, macos/, windows/, linux/ y fake/
├── apps/
│   ├── desktop/                 Aplicación compartida
│   │   ├── src/                 Vistas, estado y estilos comunes
│   │   └── src-tauri/           Puente Rust y adaptadores del sistema
│   └── macos/Diagnostic/        Herramienta AppKit existente para probar el protocolo
├── tests/
│   ├── contracts/               Mismos mensajes y eventos para las tres plataformas
│   ├── integration/             Git, procesos y recuperación
│   └── desktop/                 Aplicación de ensayo y pruebas por sistema
└── piloto/                      D-001 reproducible con Node
```

Este árbol describe el objetivo. La entrega actual incluye también los primeros módulos de legion y legion-cli, SQLite, pruebas y un piloto temporal sin worktrees. El paquete de escritorio previsto incluirá los recursos compilados de la interfaz. Node puede intervenir en la compilación. El caso D-001 sí lo utiliza.

## 4. Archivos, Git y terminal

### Explorador

**Archivos** abre un editor temporal al pulsar un archivo de texto del árbol. Un enlace del chat solo selecciona el archivo y ofrece **Editar**, **Abrir con…**, **Mostrar en carpeta** y **Adjuntar al chat**. En Git, pulsar un cambio abre exclusivamente su comparación. Nada de lo que haga un agente abre el editor automáticamente.

### Editor contextual

![Editor temporal de un archivo con las pestañas de proyecto visibles](Editor.png)

- **Entrada y salida.** Un documento activo por proyecto. La cabecera indica ruta, estado y acciones Guardar y Volver al chat. Escape vuelve al hilo. Se mantienen los adjuntos, el borrador y la posición. Cambiar de pestaña conserva el texto sin guardarlo ni enviarlo al modelo.
- **Edición mínima.** Números de línea, resaltado de sintaxis, búsqueda, selección, deshacer y rehacer. Guardado explícito con ⌘S o Ctrl+S. El editor no se muestra en el arranque ni abre una pestaña de proyecto por archivo.
- **Integridad.** Validar ruta y permisos de escritura antes de guardar. Conservar codificación y finales de línea. Comparar la huella leída con la versión en disco, escribir de forma atómica si coincide y actualizar Git sin preparar el cambio. Ante modificaciones externas o del agente, conservar el borrador y pedir resolución. No sobrescribir ni aplicar un parche obsoleto.
- **Protección del trabajo.** Al sustituir un documento, cerrar el editor o cerrar el proyecto con texto pendiente, ofrecer Guardar, Descartar o Cancelar. Guardar no ejecuta código, no crea un commit ni comparte el archivo. Los binarios y formatos no admitidos se abren fuera de Daedalus.

### Acciones del sistema

La apertura externa usa los mecanismos de macOS, Windows o Linux. Si no hay asociación, ofrecer el selector de aplicación del sistema. **Mostrar en carpeta** revela el elemento en Finder, el Explorador de archivos o el gestor de Linux. Si se cancela una acción externa, conservar el chat tal cual.

El menú contextual ofrece **Abrir con…**, **Mostrar en carpeta**, copiar ruta y adjuntar al chat. El arrastre añade una referencia visible que puede retirarse antes de enviar. Respetar la raíz elegida, enlaces simbólicos y exclusiones de secretos. Añadir crear, renombrar, mover y enviar a la papelera con confirmación cuando corresponda.

### Control de versiones al estilo de VS Code

**La comparación de cambios se muestra exclusivamente dentro de la pestaña Git.** Al pulsar **Revisar cambios** desde el chat se activa Git, se selecciona el archivo correspondiente y se expande la barra lateral si hace falta. El diff ocupa el espacio de Git y se cierra al volver a Archivos. En pantallas estrechas se utiliza el formato unificado. El terminal inferior queda reservado para la consola.

![Comparador en la pestaña Git con el chat y el borrador intactos](Git.png)

| Momento | Vista y acción | Garantía |
|---|---|---|
| Trabajo del agente | **Revisar cambios** compara la revisión base con la propuesta aislada. El usuario elige **Aplicar**, **Pedir cambios** o **Descartar**. | Aplicar deja el cambio en el árbol de trabajo sin preparar. Descartar conserva la copia principal. |
| Cambios propios o aplicados | La pestaña **Git** separa *Cambios* y *Preparados*. Muestra añadidos, modificados, eliminados, renombrados y archivos nuevos. | Puede usarse sin agentes conectados. Una modificación local no bloquea la gestión normal de Git. |
| Diferencias | Dentro de Git, seleccionar un cambio compara el índice con la copia local o HEAD con el índice. Vista en paralelo o unificada según el ancho. | El mismo archivo puede aparecer en las dos listas. Marcar los binarios y explicar cuándo no hay comparación de texto. |
| Preparar y confirmar | Preparar o retirar por archivo. Editar el mensaje y crear un commit desde la propia barra lateral. | Comprobar de nuevo el índice. Confirmar exclusivamente lo preparado, sin añadir archivos implícitamente. Los errores de firma o hooks quedan visibles. |
| Sincronizar | Historial, ramas, fetch, pull y push como operaciones independientes. Ofrecer ayuda con conflictos. | Commit y publicación son decisiones separadas. Un conflicto conserva los archivos para revisión. |

El primer cliente debe permitir el flujo completo hasta **commit local**. Después se incorporarán preparación por fragmentos, mensajes sugeridos, historial gráfico y sincronización. Referencias de comportamiento y semántica de Git en [VS Code](https://code.visualstudio.com/docs/sourcecontrol/staging-commits), [git diff](https://git-scm.com/docs/git-diff) y [git commit](https://git-scm.com/docs/git-commit).

### Terminal

El usuario elige el intérprete instalado, la raíz del proyecto o la copia de una tarea. Mostrar siempre la ruta y rama. Admitir entrada interactiva, redimensionado, interrupción y cierre de sesión. Separar el terminal del usuario de los procesos y registros de los agentes. Los mensajes de IA nunca se pegan ni ejecutan automáticamente en su sesión.

**D-021.4 en macOS.** Una conexión autorizada inicia una shell en la raíz concedida. En el escritorio, cada proyecto conserva su PTY en la conexión del controlador. Ocultar el panel mantiene la conexión y cerrarla termina la sesión. La terminal tiene los permisos del usuario. La raíz inicial no limita el acceso a otras carpetas. El permiso de terminal se reserva al usuario y se mantiene separado de las herramientas de los agentes.

**Modo TUI de Daedalus · idea aplazada.** Explorar más adelante un cliente de texto de pantalla completa para trabajar desde una terminal sin abrir la ventana gráfica. Reutilizar el protocolo de Legion para chat, proyectos, objetivos, revisiones y Git. Mantener la lógica de negocio en el motor y compartir las reglas de permisos. Sin fecha ni dependencia para la primera versión de escritorio.

## 5. Independencia del proveedor

**Decisión de arquitectura.** La identidad de un proyecto, un hilo, una tarea o una prueba la crea Legion. El identificador remoto es opcional, se guarda por adaptador y puede caducar sin invalidar el trabajo. Las credenciales y los formatos privados permanecen en la integración que los necesita.

### Contratos del motor

| Contrato propuesto | Qué ofrece | Qué queda en Legion |
|---|---|---|
| `ModelProvider` | Identificar modelos, declarar capacidades, generar una respuesta, transmitir eventos y cancelar si se admite. | Selección de contexto, presupuesto, validación de llamadas y tratamiento de errores. |
| `Coordinator` | Proponer un plan, encargar tareas y revisar resultados. Puede ser un agente externo o el ciclo de Legion sobre un modelo. | Cola, políticas, historial de operaciones y decisión de continuar. |
| `AgentExecutor` | Ejecutar una tarea acotada y devolver eventos, cambios y evidencias. | Worktree, pruebas, verificación de alcance y aprobación. |

Un mismo producto puede desempeñar varios roles. Probarlos por separado. Un proveedor nuevo se añade con su configuración y pruebas de contrato, sin tocar la interfaz compartida, el esquema del grafo ni la cola. Con todos los modelos desconectados siguen disponibles el historial, el explorador, la búsqueda local, Git y la terminal.

### Detección de capacidades

Al configurar un destino, registrar por modelo el uso de herramientas, visión, límite de contexto, salida estructurada, llamadas paralelas y respuesta progresiva. Cada capacidad tiene estado **verificada**, **no disponible** o **desconocida**. Combinar la declaración del adaptador con una prueba mínima autorizada sin información del proyecto. Revalidar si cambia el modelo o la versión.

- Con solo texto se permiten conversación y resumen. Para coordinar automáticamente hace falta demostrar una llamada válida y la recepción de su resultado. Una respuesta en texto libre nunca se convierte por sí sola en una orden.
- Sin visión se omiten las imágenes y puede usarse información accesible autorizada. Sin paralelismo se serializan llamadas. Sin streaming se muestra el resultado al terminar. Si la ventana de contexto es pequeña, reducir primero los fragmentos secundarios.
- Si falta una capacidad esencial, pausar esa función, explicar el motivo y ofrecer un destino compatible. La selección de un modelo nunca concede permisos nuevos.

### Quién coordina y quién trabaja

**Coordinación sin clave de API propia.** En ciclos de equipo pueden coordinar y revisar las CLI de Codex, Claude Code y OpenCode con su propia autenticación. El adaptador genérico `api` es opcional. Comprobar el rol con `legion providers --role cycle_coordinator` y la selección con `legion mode plan`. La conexión y la cuota dependen del proveedor configurado.

**Modo por proyecto.** En Proyecto → Equipo se elegirá entre **Directo** y **Equipo**. En Directo solo se muestra un selector de agente. El proyecto puede usar exclusivamente Claude Code, Codex, Antigravity u OpenCode. No hace falta una API de coordinación. Legion no reparte tareas, no cambia de agente automáticamente ni copia la conversación a otro proveedor. La herramienta seleccionada conserva sus propios permisos. Si falta el ejecutable, se muestra cómo configurarlo. La CLI actual hereda la terminal. La integración del chat de escritorio queda pendiente.

**Esfuerzo por proyecto.** El selector Manual / Automático conserva los ajustes de ambos modos. En automático, tres niveles de complejidad determinan el esfuerzo del modelo principal y, si existe, del ejecutor. La vista previa muestra el motivo y permite cambiar un nivel solo para ese encargo. El historial conserva la decisión en las rutas gestionadas por Legion. En el chat de terminal, el cálculo se realiza con el mensaje inicial de la sesión. La futura interfaz nativa podrá recalcularlo al enviar cada tarea. [Comandos y límites actuales](README.es.md#esfuerzo-por-proyecto).

**Directo con roles nativos.** Al elegir Solo Claude, el usuario puede mantener los ajustes originales, elegir modelo principal o añadir un ejecutor. Opus puede coordinar y Sonnet ejecutar dentro de una única sesión de Claude Code. El control de participación permite pedir que el principal también implemente. Se configura mediante el comando `mode direct claude --model opus --executor sonnet`. Cada rol admite su propio esfuerzo. En modo de un solo modelo se ocultan el segundo selector y el control de participación. El chat individual deshabilita Agent. La CLI permite probar ambos perfiles con `claude-test`. [Resultados verificados](piloto/CLAUDE.md). Las demás CLI conservan el modo directo básico.

**Project Discovery en macOS.** [D-014](piloto/DISCOVERY.md) integra detección, verificación aislada y selección de dependientes declarados en la CLI y el ciclo. Se probaron Rust, Python y Node en automático, manual y asistido. Go requiere validación con su toolchain. Quedan los verificadores de otros ecosistemas, el análisis de CI y la inferencia de dependencias.

**Codex como ejecutor en macOS.** El [piloto D-013](piloto/CICLO.md#d-013) comprobó la delegación real desde OpenCode Go a Codex con esfuerzo bajo y un intento. Las pruebas pasaron y Clippy detuvo el ciclo. Al repetir D-013 con recuperación del aviso previo, Luna superó las pruebas y Clippy. DeepSeek revisó favorablemente el parche en el primer intento.

**Ciclo mixto D-012 en macOS.** OpenCode Go con DeepSeek V4.1 Flash Fast planifica y revisa. Claude Code con Sonnet implementa. Legion comprueba el parche en una copia y espera la aprobación humana. [Ensayo reproducible](piloto/CICLO.md#d-012). La variante gratuita devolvió HTTP 429 antes de delegar.

**Primera ruta comprobada en Equipo.** OpenCode Go redactó el encargo D-001. Claude Code propuso los argumentos de padStart y Legion comprobó las dos pruebas en una copia temporal. El comando `delegate` también admite encargos de texto. La revisión del parche sigue en manos del usuario. La planificación de varios pasos y los relevos arbitrarios quedan pendientes.

**En Equipo hay dos decisiones independientes.** Primero se elige qué conexión coordina el proyecto. Después se decide si esa misma conexión puede asumir trabajo. Una conexión puede ser una CLI, un modelo servido por una API o un modelo local. OpenCode Go es el ejemplo de configuración personal. Legion no exige su presencia ni mantiene una lista cerrada de coordinadores.

En **Proyecto → Equipo**, Daedalus muestra el coordinador, un interruptor **Permitir que el coordinador también trabaje** y la lista de participantes disponibles. El compositor permite ajustar esas opciones solo para el encargo actual. Al terminar se recupera la configuración del proyecto. Si cambia el coordinador se vuelve a calcular el reparto aplicando la misma regla al nuevo responsable.

| Modo | Qué hace el coordinador | Quién puede recibir trabajo |
|---|---|---|
| **Solo coordinar** · valor inicial propuesto | Descompone la solicitud, distribuye, supervisa el progreso y resume los resultados. | Otros participantes habilitados. El coordinador queda excluido de la implementación, la revisión técnica y las pruebas como agente. |
| **Coordinar y participar** | Mantiene la coordinación y puede asumir una subtarea si conviene. | Los participantes habilitados y el propio coordinador en un contexto de trabajo separado. Participar es una posibilidad, nunca una obligación. |

El interruptor afecta al reparto de trabajo. Una pregunta normal sigue llegando al modelo elegido en ambos modos. Los permisos para modificar archivos, ejecutar pruebas, usar Computer Use o enviar información siguen siendo independientes. Permitir participar no otorga permisos de escritura.

![Configuración de equipo con la cabra en ambos papeles y el contexto de la tarea](Equipo.png)

**Ejemplos de reparto**

| Configuración | Ejemplo de recorrido válido |
|---|---|
| OpenCode coordina y participa con Claude Code | OpenCode prepara una prueba, Claude Code implementa y devuelve la corrección a OpenCode para la revisión técnica. |
| OpenCode solo coordina con Claude Code | Claude Code implementa. Legion ejecuta las comprobaciones autorizadas. OpenCode comunica el resultado. Una revisión independiente queda pendiente si no hay otro revisor. |
| Cabra 🐐 coordina a Codex, Claude Code y Antigravity | Codex implementa, Claude Code revisa y Antigravity reproduce el fallo. Si se permite participar a la cabra, también puede corregir una prueba o encargarse de otra subtarea. |
| Directo con una conexión | Abrir solo la CLI del agente en la carpeta elegida y conservar la selección al reiniciar. |
| Equipo con una conexión disponible | Con participación activa, puede coordinar y ejecutar en contextos distintos si tiene capacidad. En modo exclusivo se conserva el plan y se ofrece activar la participación o añadir otro agente. |

**Reglas de Legion**

1. Resolver configuración de proyecto y excepción de tarea. Guardar la política efectiva, el coordinador y la lista de destinos permitidos junto a la tarea. Los trabajos ya iniciados no cambian de rol a mitad de una operación.
2. Filtrar por disponibilidad, permisos y capacidades. Excluir en modo exclusivo la identidad del coordinador, también si se accede mediante otro alias del mismo perfil. Si no queda un destino válido, pausar y explicar qué falta. Nunca cambiar de modo ni enviar a un proveedor nuevo en silencio.
3. Para un modelo por API, Legion proporciona el ciclo de herramientas para la coordinación y otro contexto acotado para el trabajo. Una CLI externa puede recibir el mismo encargo mediante su adaptador. Ninguna marca tiene un papel reservado. Si un modelo solo ofrece texto, puede asistir en tareas de texto, pero no dirigir el flujo autónomo hasta validar el uso de herramientas.
4. Si el coordinador participa, crear una subtarea con identidad, contexto, permisos y presupuesto propios dentro del presupuesto global. No se repite el mensaje de coordinación ni se da al trabajador poder para generar otros coordinadores. La autorrevisión se identifica como tal y nunca cuenta como revisión independiente.
5. Cada participante puede solicitar un relevo mediante una herramienta o una respuesta estructurada. Legion valida el siguiente destino, detiene la escritura anterior y entrega objetivo, cambios, fuentes, pruebas y pendientes. El historial conserva origen, destino y motivo. Se puede volver a un agente anterior si hay trabajo nuevo. Bloquear una petición duplicada o un ciclo sin progreso.
6. Si un participante se desconecta, conservar los resultados y reanudar únicamente el trabajo pendiente con un destino permitido. Varias instancias pueden compartir cuenta y límites de uso. El uso de una CLI oficial depende del acceso autorizado para esa herramienta. No se exige tener cuatro claves API para configurar un equipo.

**La cabra también trabaja.** Una API compatible puede planificar y, si el usuario lo permite, utilizar las herramientas que Legion le expone para ejecutar una parte del plan. El contrato de integración es el mismo que para el resto del equipo.

### Delegación automática a subagentes · D-020

**D-020.1 · Implementado en los ciclos de equipo del host.** [Guía y aceptación](piloto/CICLO.md#d-0201). Política manual de inicio, propuesta con confirmación y reparto automático. Una generación de tareas de texto con dependencias, alcance por archivo, destinos explícitos, presupuesto de llamadas y ejecución paralela. Se guarda cada grupo confirmado. Se puede pausar, arrancar otro host y continuar. Cancelar detiene el grupo. La revisión consolidada espera autorización humana. Probado con CLI simuladas.

**D-020.2 · Objetivos autónomos en el host.** [Flujo de /goal](piloto/CICLO.md#d-0202). Comando explícito en la CLI con objetivo, archivos y presupuesto. El coordinador puede encargar una corrección al ejecutor de una tarea existente si falla la comprobación conjunta o el revisor automático solicita cambios. El host conserva el plan, las ediciones y las huellas ya probadas. Al reanudar, valida la base y repite la verificación antes de solicitar revisión. Aplicar sigue requiriendo decisión humana.

**D-020.3 · Recuperación y falta de progreso.** El host registra cada autorización de envío antes de liberar al ejecutor. Al reiniciar, una etapa segura queda pausada para reanudarla con permiso y la misma base. Un grupo interrumpido con envíos inciertos queda bloqueado entero. Legion corta también las reparaciones que repiten un diagnóstico reconocido. [Criterios y límites](piloto/CICLO.md#d-0203).

**D-020.4 · Comparativa reproducible.** [Prueba del reloj](piloto/CICLO.md#d-0204) con agentes simulados y cinco escenarios. Se comparan llamadas por rol, bytes de entrada y salida, verificaciones y tiempos. Los dos ciclos deben llegar al mismo diff en los casos resueltos. La detección de bucles reduce comprobaciones y puede ahorrar llamadas. El diagnóstico dirigido y el reparto pueden añadir llamadas. Se mantienen los valores predeterminados.

**D-020.5 · [Ejecución adaptativa](piloto/CICLO.md#d-0205).** Optativa por proyecto o encargo de equipo. El host combina la complejidad estimada, los archivos editables, los intentos, el límite de llamadas y el paralelismo. Guarda el modo elegido y registra el motivo. El ciclo fijo reserva la revisión y reutiliza el plan. El autónomo limita el número de tareas para conservar margen de corrección. La elección no consulta proveedores ni modifica la política de esfuerzo.

**D-020.6 · [Tiempo activo acumulado](piloto/CICLO.md#d-0206).** El host guarda el gasto por ciclo en SQLite y conserva el saldo al reanudar o cambiar de coordinador. El límite opcional por grupo de subagentes o reparación cabe dentro del presupuesto global. Las pruebas cubren el reinicio en pausa, la reserva ante caída y el cierre de dos procesos bloqueados.

**Pendiente de D-020.** Queda el menú de comandos del cliente. D-022.4 gestiona reservas compartidas para objetivos autónomos. El aprendizaje local sigue desactivado.

**Objetivo de producto.** En Proyecto → Equipo y en cada encargo se podrá elegir entre **Manual** (valor inicial), **Proponer reparto** y **Automático**. En manual el agente trabaja solo salvo delegación explícita. En propuesta explica el reparto y espera confirmación. En automático, un agente habilitado para coordinar puede delegar subtareas en subagentes del mismo proveedor o de otras conexiones aprobadas. La capacidad de delegar es independiente de que el coordinador también implemente. Una conversación normal nunca dispara esta política por sí sola.

1. Elegir la vía directa para trabajo pequeño o estrictamente secuencial. Para trabajo divisible, estimar el ahorro de tiempo teniendo en cuenta preparación, espera, revisión e integración. Identificar dependencias, recursos de escritura y criterios de aceptación.
2. Legion valida el plan, los límites del proyecto y las capacidades de D-019. Cada hijo recibe un ID, un contexto mínimo y un presupuesto descontado del padre. Limitar profundidad, concurrencia, tiempo, reintentos y cuota compartida de D-022. Sin permiso explícito para volver a delegar, el hijo solo puede proponer un relevo.
3. Ejecutar en paralelo únicamente ramas independientes. Serializar escrituras que se solapen o usar entornos aislados y resolver conflictos antes de integrar. Recoger evidencias, ejecutar verificaciones comunes y presentar un resultado consolidado para aprobación. Cancelar el padre detiene a sus hijos. Recuperar el árbol tras una caída sin repetir efectos.
4. Si el proveedor gestiona subagentes internos, exigir que sus controles permitan respetar la política. Si no se puede medir o limitar el reparto, mantener la ejecución bajo Legion o pedir intervención.

**Aceptación con Cabra.** Simular dos ramas independientes, una modificación en conflicto y una revisión que dependa de ambas. Comprobar paralelismo, exclusión de escrituras, límites de cuota y profundidad, cancelación conjunta y cero subagentes en modo manual. Comparar tiempo total y consumo con la ruta directa para saber si compensa.

<a id="legion-adaptive-routing"></a>
### Legion Adaptive Routing · Selección de modelos después de la primera alpha

**Propuesta opcional por proyecto, desactivada inicialmente.** Recomendar un modelo y nivel de esfuerzo para cada rol y tipo de tarea. D-020.5 decide cómo organizar la ejecución. Esta función ordenará los candidatos aptos según D-019, respetando los permisos, la privacidad, las preferencias y las reservas de D-022. Una selección manual siempre prevalece dentro de esos límites.

#### Qué información usa Legion

| Señal | Cómo influye en la decisión |
|---|---|
| Benchmarks públicos | Para modelos nuevos, usar como orientación inicial resultados de tareas afines, por ejemplo SWE-bench para cambios en repositorios o Terminal-Bench para terminal. Registrar fuente, fecha, versión del modelo y de la prueba, herramientas y esfuerzo. Comparar solo condiciones equivalentes. La ausencia de resultados deja la capacidad sin evaluar. |
| Coste de API | Estimar antes de ejecutar con las tarifas vigentes del proveedor, la moneda y los tokens previstos de entrada, salida y caché. Incluir coordinación, revisión, subagentes y reintentos. Conciliar con el importe facturado cuando esté disponible. Identificar las estimaciones y conservar los precios históricos. |
| Cuota de suscripción | Consultar la ventana más restrictiva de la cuenta, sus reservas, la próxima renovación y la antigüedad de la lectura. Distinguir consumo observado, estimado, caducado o desconocido. Si hay actividad simultánea ajena, evitar atribuir toda la variación a una tarea. No convertir porcentajes de cuota en dinero ni activar pago por uso al agotar una suscripción. |
| Resultados reales | Agrupar por proyecto, tarea, complejidad, lenguaje, rol, adaptador y versión, modelo y esfuerzo. Medir duración, reintentos, correcciones, pruebas, revisión y decisión del usuario por separado. Distinguir los fallos del cambio de los de entorno, cancelaciones y límites de cuota. Un resultado sin verificar queda pendiente de evaluación. |

#### Decisión y aprendizaje

1. Filtrar por capacidades requeridas, destinos autorizados, presupuesto por tarea, proyecto o mes y cuota disponible. Si ninguna ruta cumple los límites, explicar el motivo y ofrecer esperar o elegir otra opción autorizada.
2. Aplicar la política del proyecto. **Manual** mantiene la elección del usuario. **Economía** minimiza el coste esperado por tarea verificada, incluyendo intentos fallidos. **Equilibrado** pondera calidad, coste y tiempo. **Calidad** prioriza la probabilidad de éxito. **Conservar cuota** protege las reservas para tareas difíciles. **Local primero** favorece modelos locales aptos.
3. Dar más peso a los resultados recientes del propio proyecto a medida que se acumulan tareas comparables. Con pocas muestras o tras un cambio de versión, indicar la incertidumbre y conservar las preferencias del usuario. Mostrar el motivo, las alternativas, el tamaño y la antigüedad de la muestra y qué datos faltan.
4. Empezar con recomendaciones consultables. Reordenar automáticamente solo tras una autorización adicional. Mantener el consentimiento para compartir contexto o cambiar de destino. Nunca ampliar permisos, elevar presupuestos, repetir una acción incierta ni permitir que una respuesta del proveedor modifique estas reglas.

**Privacidad y control.** Reutilizar verificaciones existentes y estadísticas agregadas locales por proyecto. No guardar en estas estadísticas prompts, respuestas, código ni secretos. Cero telemetría y ninguna llamada adicional a modelos para puntuar. Permitir consultar, desactivar y borrar el aprendizaje. Un modelo desconocido conectado mediante la API genérica puede aprender de sus resultados sin figurar en ningún catálogo.

**Comparación a ciegas opcional.** Cuando ya existan dos resultados comparables del mismo proyecto y revisión, ofrecer una vista local A/B en orden aleatorio. Ocultar las etiquetas de modelo, proveedor y coste hasta votar, empatar o descartar la comparación. Mostrar las pruebas y omisiones de ambos. Registrar la preferencia por separado de la corrección verificada, sin generar candidatos adicionales ni duplicar el historial.

#### Criterios de aceptación con simuladores

- [ ] La comparación reutiliza dos resultados autorizados sin enviar solicitudes. Si cambia la revisión o el alcance, se excluye el par. Una preferencia visual no convierte una prueba fallida en un éxito.
- [ ] Un modelo con mejor benchmark inicial pierde prioridad en Rust tras fallos verificados repetidos, sin penalizar su rendimiento en documentación ni alterar otro proyecto.
- [ ] Una ruta barata por llamada pierde frente a otra con menor coste total por tarea resuelta. Los reintentos y la coordinación se cuentan una sola vez. Una tarifa desconocida nunca se considera gratuita.
- [ ] Dos instancias con la misma cuenta respetan la reserva compartida. Una cuota agotada o desconocida no provoca un salto automático a una API de pago.
- [ ] Con un adaptador nuevo sin benchmarks se explica la incertidumbre. Cambiar de versión reduce la confianza. Borrar el aprendizaje elimina su influencia y el modo manual conserva el modelo elegido.

### Cambio de modelo o coordinador

1. Detener nuevas delegaciones y comprobar el estado de cada operación en curso. Esperar a que termine, cancelarla de forma verificable o marcarla como incierta. Nunca repetir una acción incierta automáticamente.
2. Guardar un punto de control con el objetivo, hilo local, revisión base, huella del parche, operaciones completadas, pruebas, decisiones y pendientes. Cerrar cualquier sesión de Computer Use.
3. Elegir destino, verificar sus capacidades y presentar al usuario el contexto que recibiría. Al pasar de local a externo, solicitar autorización para compartir los datos. Mantener el destino anterior si se cancela antes del envío.
4. Crear una sesión nueva en el destino y aportar solo el contexto permitido. Conservar los identificadores locales y la clave de cada operación. La sesión privada anterior y sus credenciales no se transfieren.
5. Reconciliar repositorio, evidencias y tareas antes de continuar. Si el parche ya está verificado, reanudar en revisión. El cambio de modelo no implica ejecutar otra vez ni aprobar.

**Prueba de la cabra 🐐.** Un adaptador ficticio debe poder relevar al coordinador inicial con OpenCode desactivado y sin red. El perfil de solo texto puede explicar el último fallo. El perfil con herramientas puede consultar las pruebas pendientes y proponer la siguiente acción. Ninguno puede confirmar cambios por el usuario.

### Primeros adaptadores

| Conexión | Uso previsto | Validación necesaria |
|---|---|---|
| [OpenCode](https://opencode.ai/docs/cli/) con [Go](https://opencode.ai/docs/console/go/) u otro proveedor compatible | Como ejemplo, API Go para el modelo y CLI de OpenCode como agente. Ambos caminos son opcionales y se prueban por separado. | Comprobar que el modelo seleccionado llama correctamente a las herramientas. |
| [Codex CLI](https://developers.openai.com/codex/noninteractive/) | Implementación, revisión o coordinación si el perfil supera el contrato correspondiente. | Verificar permisos, cancelación, acceso y lectura de resultados. |
| [Claude Code](https://code.claude.com/docs/en/cli-reference) y [Antigravity CLI](https://antigravity.google/docs/cli/headless/) | Trabajo, revisión y relevos entre CLI oficiales. El rol de coordinación se habilita tras comprobarlo por adaptador. | Integrar y probar cada adaptador por separado, sin depender de funciones exclusivas de sus aplicaciones gráficas. |
| API configurable | Conexión directa al modelo mediante un adaptador para su protocolo, con URL, modelo y referencia a credenciales. | Probar conversación, herramientas y cancelación sin instalar OpenCode. Una URL por sí sola no garantiza compatibilidad. |
| [Ollama](https://docs.ollama.com/api/chat) | Modelo local optativo para chat, ejecución, revisión o coordinación según capacidades. Interpretación de imágenes solo con modelos compatibles y validados. | Si está ausente, el chat y el resto de agentes siguen disponibles. |

**Reparto de funciones.** El coordinador solicita una delegación mediante `task_delegate`. Los participantes proponen relevos mediante `task_handoff`. Legion comprueba el identificador de solicitud, el ejecutor, el alcance y la prueba autorizada. Devuelve un identificador de tarea. Las consultas `agents_list`, `task_status` y `task_result` muestran capacidades y evidencias sin volver a ejecutar la tarea.

**Pruebas ordinarias.** Compilar, reproducir el fallo, ejecutar las pruebas autorizadas y revisar el parche. Ante un error atribuible al cambio, devolver al ejecutor la salida mínima necesaria y repetir dentro del presupuesto acordado. Un resultado sin verificar se identifica como tal.

**Pruebas de ventana y ajustes.** Si hay que interactuar con una interfaz, Legion propone una sesión de [Computer Use](COMPUTER_USE.md) limitada a la aplicación objetivo. Tras autorizarla, puede abrirla, observar los controles, hacer clic, escribir, comprobar el resultado y devolver evidencias al hilo. Cambiar una preferencia requiere un permiso específico para ese ajuste. El usuario siempre puede detener la sesión.

**Cuentas y costes.** Cada herramienta mantiene su inicio de sesión. No se extraen credenciales, no se suman cuotas y no se cambia a facturación por API automáticamente. Un límite detiene el intento y permite elegir otro destino autorizado. Sin información oficial se muestra «Cuota desconocida». Antes de distribuir se revisan las condiciones de [OpenAI](https://help.openai.com/en/articles/11369540-using-codex-with-your-chatgpt-plan), [Anthropic](https://code.claude.com/docs/en/legal-and-compliance) y [Google](https://antigravity.google/docs/faq/).

### Varias instancias y consumo por cuenta · D-022

**D-022.1 · [Planificador local y simulación](piloto/CUOTAS.md).** Implementado en Rust con reservas atómicas en SQLite, reloj simulado, ventanas simultáneas y deduplicación. La CLI permite reproducir escenarios sin inferencias. Conectado a objetivos autónomos en D-022.4.

| Entrega | Estado y criterio |
|---|---|
| D-022.2 · [Instancias y perfiles](piloto/CUOTAS.md#registro) | Registro persistente en el host con permiso por raíz. Probados dos proyectos con perfil compartido y otro adaptador independiente. Historial detallado acotado y reservas inciertas retenidas. D-022.6 añade identificación para Codex cuando comunica la cuenta. |
| D-022.3 · [Lecturas y uso](piloto/CUOTAS.md#usage) | CLI y host con `/usage`, caché y actualización explícita por perfil. Codex verificado en vivo. Go y Claude probados con datos simulados. Las ventanas se separan de los turnos locales y los datos ausentes o caducados. |
| D-022.4 · [Ejecución](piloto/CUOTAS.md#automatic) | Implementada para `/goal` con autorización por proyecto. Reservas por perfil, tres modos, pausa persistente y un reintento ante 429 con plazo explícito. Reinicio, cancelación y corrección probados con proveedor simulado. Chat y ciclos fijos conservan su comportamiento. |
| D-022.5 · [Aceptación de cuotas](#aceptacion-cuotas) | En curso con simuladores. Falta validar el flujo automático con proveedores reales, el consumo externo y el aislamiento de las reservas al cambiar de cuenta. |
| D-022.6 · [SQLite y perfiles](piloto/CUOTAS.md#perfiles) | Esquema 9 con copia previa y catálogo de cuentas. Codex simulado con dos cuentas, pausa al cambiar de sesión y recuperación sin reenvío. Pendiente validación con cuentas reales. |

**Objetivo.** Abrir varias instancias simultáneas de Claude Code, Codex, Antigravity u OpenCode. Cada instancia tiene alias, identificador estable, proyecto, sesión, rol, modelo, esfuerzo y estado propios. Conservar el modo de agente único. Aislar las escrituras concurrentes mediante worktrees o ponerlas en cola si comparten carpeta.

Separar la instancia del perfil autenticado y del límite de uso. Permitir cuentas distintas cuando la herramienta admita perfiles aislados oficialmente. Si solo admite una sesión global, indicar esa limitación sin cambiar la cuenta activa de otra instancia. Guardar referencias y alias locales, sin copiar credenciales.

**Panel de consumo y comando `/usage`.** La CLI ya incluye la consulta. En el futuro cliente, mostrar las siguientes vistas desde el chat y enlazarlas desde `/status`.

- Por cuenta, presentar porcentaje gastado y restante por ventana o grupo de modelos, momento de reinicio, fuente y última actualización. Identificar con claridad las cuotas compartidas. Si dos instancias muestran el mismo 70 % gastado, la cuenta sigue al 70 %. No sumar porcentajes entre cuentas ni ventanas.
- Por instancia, proyecto y tarea, registrar invocaciones, reintentos, tokens y coste cuando existan datos fiables. Separar consumo observado por Legion del uso externo incluido en la cuota total. No repartir una variación del saldo entre sesiones simultáneas sin evidencia. Marcar los datos estimados, caducados o ausentes. No confundir la ventana de contexto con la cuota del plan.
- Permitir configurar alertas y una reserva mínima por cuenta. Coordinar la concurrencia antes de lanzar tareas o reintentos. Si se alcanza la reserva, pausar los nuevos encargos que usen ese límite y ofrecer esperar o elegir otro perfil autorizado. Si el dato está desactualizado, solicitar confirmación cuando haya una reserva configurada. La reserva es orientativa cuando existe consumo externo o hay llamadas en curso.

#### Gestión de ventanas de cinco horas y reservas compartidas

Implementar un planificador determinista en Rust, sin inferencias para medir o distribuir cuota. Funciona también en equipos sin servidor. Los adaptadores registran por cuenta y grupo de cuota la duración, el gasto, el próximo reinicio en UTC, la fuente y la antigüedad del dato. Respetar a la vez las ventanas de cinco horas, semanales, mensuales o específicas que comunique el proveedor. No asumir reinicios a horas fijas ni que una ventana nueva restablece las demás. En [OpenCode Go](https://opencode.ai/docs/console/go/) comprobar el consumo compartido entre modelos y distinguir el consumo observado del saldo total.

| Saldo restante en la ventana más restrictiva | Política inicial configurable para tareas autónomas |
|---|---|
| Más del 50 % | Concurrencia normal dentro del presupuesto. |
| Más del 25 % y hasta el 50 % | Reducir concurrencia y, si está permitido, esfuerzo. |
| Más del 10 % y hasta el 25 % | Priorizar trabajo importante. |
| Hasta el 10 % | Reservar para uso manual. No lanzar inferencias automáticas. |

1. Ofrecer modos manual, ahorro, equilibrado y nocturno. El horario nocturno limita cuándo trabajar y respeta las reservas. Permitir ajustar umbrales y presupuesto por cuenta. Nunca activar facturación adicional, rotar cuentas para eludir límites ni cambiar de proveedor sin autorización.
2. Antes de cada llamada o reintento, comprobar todas las ventanas y descontar las reservas de llamadas en curso de forma atómica. Si el escritorio y el servidor comparten cuenta, acordar un único administrador de reservas con vencimiento y prioridad al uso manual. Reconciliar con los datos del proveedor y el consumo externo. Sin coordinación fiable, pausar la autonomía compartida. Las reservas son preventivas, no garantizan el coste final de una llamada.
3. Al tocar la reserva, guardar el progreso y el motivo de espera en SQLite. Seguir con las pruebas locales autorizadas que no requieran IA. Al llegar el reinicio comunicado, refrescar el saldo sin inferencias, comprobar los demás límites y reanudar solo pasos pendientes seguros. Ante cuota desconocida o caducada, pausar el trabajo desatendido. Ante un 429, distinguir saturación temporal de cuota agotada y respetar los tiempos de espera del proveedor.
4. Probar con reloj simulado una ventana que comienza con el primer uso, el reinicio de cinco horas con la cuota semanal agotada, dos instancias que compiten por la última reserva, consumo manual desde el Mac, desconexión, reinicio del servidor y una única reanudación. Los contadores se conservan en los motores del usuario, sin telemetría.

**Fuentes que debe validar cada adaptador.** [Codex App Server](https://developers.openai.com/codex/app-server/) ofrece `account/rateLimits/read` y eventos de actualización. [Claude Code](https://code.claude.com/docs/en/statusline) expone `rate_limits` en la línea de estado cuando la sesión lo permite. [Antigravity CLI](https://antigravity.google/docs/cli/commands/usage/) permite consultar su panel interactivo con `/usage` o `/quota`. Si solo hay panel interactivo, ofrecer abrirlo. No iniciar inferencias para refrescar el contador.

**Aceptación.** Simular dos sesiones de una cuenta y otra de una cuenta distinta. Verificar deduplicación, reinicios independientes, consumo externo, datos ausentes, desconexión y bloqueo de reintentos al alcanzar la reserva. Reiniciar Legion sin duplicar registros. Confirmar que medir consumo no invoca modelos.

## 6. Memoria de grafos por proyecto

**Pregunta de referencia.** «¿Por qué tocamos el reloj y cómo sabemos que quedó bien?» Legion debe poder responder en otro hilo, aunque el proveedor original ya no esté disponible. La respuesta enlaza la incidencia, el cambio y el resultado que lo demuestra. Si una prueba corresponde a una versión anterior, se indica expresamente.

### D-016 · Primera implementación local

La CLI ya guarda relaciones dirigidas por proyecto, indexa evidencias anteriores y nuevas con FTS5 y recupera vecinos en ambos sentidos. El [ensayo D-016](piloto/aceptacion_d016.py) comprueba aislamiento y presupuesto con 15 000 relaciones sintéticas. D-015 vincula los datos al UUID del proyecto. La recuperación para el ciclo es explícita mediante `--recall`. El límite inicial es de 2048 bytes de JSON, sin estimar tokens del proveedor.

Siguen pendientes la vigencia por revisión de Git, la memoria por rama, las sustituciones con trazabilidad y la recuperación semántica. Antes de incorporar un modelo local o afinarlo, medir qué hechos relevantes se pierden con vocabulario alternativo y comparar calidad, latencia y tamaño del contexto frente a esta versión. Los contadores del ensayo permanecen locales.

### Modelo de conocimiento

```text
D-001 ── detectó ──► 65 s se mostraban como 01:5
  │
  ├── motivó ──────► decisión de usar dos cifras en los segundos
  ├── modificó ────► src/duracion.mjs ── en ──► parche P1
  └── verificó ────► dos pruebas correctas ── sobre ──► parche P1
                                                      │
                     commit local ◄── si se confirma ─┘
```

El ejemplo distingue una propuesta de un commit real. El vínculo al commit solo se crea tras comprobar qué contenido se confirmó. Una ejecución correcta sobre P1 tampoco prueba automáticamente una versión posterior.

| Capa | Datos y reglas |
|---|---|
| Conversación | Mensajes visibles y resúmenes vinculados al proyecto y al hilo. El usuario decide cuánto conservar. |
| Grafo | Nodos para tareas, errores, archivos, símbolos, decisiones, parches, commits, agentes y resultados de pruebas. Relaciones dirigidas como `MODIFICA`, `DEPENDE_DE`, `VERIFICADO_POR`, `REEMPLAZA` y `CONTRADICE`. |
| Búsqueda | [SQLite FTS5](https://www.sqlite.org/fts5.html) para nombres y texto cuando esté disponible, con búsqueda básica de respaldo. [Consultas recursivas](https://www.sqlite.org/lang_with.html) para recorrer relaciones con límite de profundidad y control de ciclos. |
| Semántica opcional | Embeddings locales posteriores para recuperar conceptos afines. Son un índice reconstruible. Cambiar de modelo de embeddings no altera los hechos guardados. |

### Cómo se registra y recupera

1. **Registrar.** Los eventos de Git y las pruebas aportan hechos observados. Una decisión explícita del usuario queda diferenciada de una inferencia sugerida por un modelo. Guardar origen, fecha, revisión o huella y evidencia para nodos y relaciones. Deduplicar por proyecto y evento.
2. **Mantener la vigencia.** Al cambiar el contenido relevante, marcar la evidencia anterior como histórica hasta verificar el nuevo contenido. Si se reemplaza una decisión, registrar el vínculo y mantener la anterior fuera del contexto vigente. Ante contradicciones abiertas, mostrar ambas fuentes.
3. **Buscar.** El constructor de contexto empieza por el proyecto activo, la pregunta, los archivos y la revisión actual. Busca coincidencias y expande inicialmente hasta dos saltos. Evita ciclos, deduplica y da prioridad a instrucciones actuales y hechos verificables. Una inferencia no se presenta como decisión del usuario.
4. **Entregar.** Incluir objetivo, restricciones, decisiones pertinentes, pruebas y trabajo pendiente dentro del presupuesto del modelo. Mostrar **Ver fuentes** y permitir excluir recuerdos. El material recuperado informa al modelo y jamás autoriza herramientas, credenciales ni cambios de permisos.
5. **Controlar.** Permitir consultar, corregir, fijar, exportar e importar los registros del proyecto en JSON versionado. Al eliminar un recuerdo, retirar sus relaciones e índices derivados, invalidar los resúmenes afectados y evitar que el mismo evento lo regenere. El borrado local no retira información enviada previamente a terceros.

La memoria se aísla por identificador local de proyecto, incluso si hay dos repositorios con el mismo nombre o ruta relativa. Los índices respetan el mismo aislamiento. Quedan fuera secretos, credenciales, capturas sin permiso y razonamiento privado. El visor navegable del grafo y los embeddings se incorporarán después de validar la recuperación textual y por relaciones. El chat sigue siendo la pantalla principal.

<a id="procedimientos"></a>
### Procedimientos reutilizables por proyecto · después de la primera alpha

**Objetivo.** Recuperar cómo se resolvió una tarea anterior, incluso si cambia el modelo. Usar el grafo y las evidencias del proyecto. La elección del modelo sigue en [Legion Adaptive Routing](#legion-adaptive-routing).

- [ ] **Proponer.** A petición del usuario o al detectar una secuencia repetida de pasos verificados, preparar una ficha local con propósito, requisitos, pasos, criterios de éxito y enlaces a las ejecuciones de origen. Usar operaciones conocidas de Legion y Project Discovery. Evitar transcripciones, comandos libres y llamadas de fondo a modelos. El usuario decide qué ficha guardar.
- [ ] **Reutilizar.** Mostrar las fichas pertinentes con su última verificación y los pasos que requieren permiso. Incluir en el contexto solo la seleccionada. Resolver los pasos contra las capacidades actuales del proyecto, comprobar requisitos y pedir las autorizaciones vigentes antes de ejecutar. Una ficha nunca concede permisos.
- [ ] **Mantener y trasladar.** Aplicar las reglas de vigencia del grafo a los requisitos de cada ficha. Ante cambios de dependencias o fallos repetidos, marcarla para revisión y explicar el motivo. Sugerir la unión de duplicados y el archivo reversible de fichas en desuso, respetando las fijadas. Incluir las fichas elegidas en la exportación de memoria de D-015, sin credenciales, permisos ni rutas absolutas. Revalidarlas al restaurar.

**Aceptación sin red.** Guardar el procedimiento para verificar el selector con TypeScript, compilación y prueba gráfica. Restaurarlo en otra ruta y recuperarlo con un segundo agente simulado. Si falta la prueba gráfica, identificar el paso pendiente y evitar que el éxito histórico valide la revisión actual. Comprobar que otro proyecto no recibe la ficha y que sugerirla no consume cuota.

## 7. Estado y recuperación

**Flujo de una tarea** · En cola → Preparando → Ejecutando → Verificando → En revisión → Aplicada o descartada.\
**Estados alternativos** · Esperando permiso, bloqueada, interrumpida, fallida o cancelada. Un chat normal puede terminar con una respuesta sin crear una tarea.

| SQLite | Datos mínimos |
|---|---|
| `projects`, `sessions`, `messages` | Raíz, rama, título, hilo local, mensajes visibles y referencias a adjuntos. Eliminación del historial por conversación. |
| `team_profiles`, `task_policies`, `handoffs` | Coordinador, participación, excepción de tarea, integrantes autorizados, origen, destino, motivo y huella de cada entrega. |
| `workspace_tabs`, `drafts` | Proyecto, raíz, rama, hilo, panel y documento activo. Recuperación local de borradores según preferencias. Sin mezclar contextos de trabajo. |
| `goals`, `goal_steps` | Proyecto, hilo, objetivo, criterios, estado, límite, intento, puntos de control, tarea vinculada y evidencias. |
| `provider_sessions`, `checkpoints` | Vínculos opcionales del hilo local a sesiones externas. Último estado coherente, operaciones realizadas y pasos pendientes. |
| `memory_nodes`, `memory_edges`, `memory_sources` | Proyecto, entidades, relaciones tipadas, origen, revisión, vigencia y nivel de verificación. Claves compuestas que impiden enlaces entre proyectos. |
| `tasks`, `attempts` | Objetivo, alcance, clave de deduplicación, ejecutor, revisión base, worktree y tiempos. Una escritura activa por proyecto inicialmente. |
| `events`, `artifacts` | Secuencia ordenada, parche, resultado de pruebas y referencias a evidencias autorizadas. Cambios de estado y evento en la misma transacción. |
| `approvals`, `desktop_sessions` | Tipo de decisión, objetivo, vigencia, huella del parche o ventana autorizada. Los permisos de escritorio activos caducan al cerrar el proceso. |

- **Cambios locales.** Si hay trabajo pendiente en el árbol principal, se permite conversar, inspeccionar y usar Git. El piloto de escritura necesita una base limpia. No apartar cambios automáticamente.
- **Aislamiento.** Un [worktree de Git](https://git-scm.com/docs/git-worktree) separa las copias de trabajo, pero comparten metadatos. Aplicar también restricciones de escritura del ejecutor. Validar rutas, archivos nuevos y enlaces. Si no se puede acotar la escritura, limitar a lectura.
- **Aplicación de parches.** Bloquear la operación, comprobar rama, HEAD, limpieza y huella del parche. Validar con `git apply --check`. Una base modificada exige revisar de nuevo. D-001 opera sobre un archivo. D-011 admite varios archivos Rust existentes.
- **Interrupción.** Detener procesos propios y acciones de escritorio, verificar su salida y liberar los bloqueos. Si hay dudas, conservar las evidencias y recuperar como interrumpida. Nunca repetir acciones o consumos a ciegas al reiniciar.
- **Privacidad.** Datos del usuario separados del repositorio. Guardar la conversación visible según sus preferencias. Excluir tokens, claves, trazas internas y capturas completas del historial por defecto.

### Memoria portable y copias de seguridad por proyecto · D-015

**Primera versión local implementada en la CLI.** El esquema 7 asigna UUID por proyecto. Legion permite exportar, verificar, restaurar, trasladar y bifurcar proyectos. La [guía operativa](piloto/PORTABILIDAD.md) recoge los límites de esta versión. La programación requiere un planificador del sistema. Quedan pendientes los controles gráficos, los conectores remotos y la validación entre sistemas operativos. Las conversaciones completas se incorporarán cuando Daedalus las almacene.

El alcance de producto se detalla a continuación.

#### Identidad y contenido

- Asignar un UUID estable a cada proyecto y migrar las relaciones existentes en una transacción, con copia previa y opción de reversión. Registrar por separado la ruta de cada equipo. Al mover un proyecto, vincular su UUID a la carpeta nueva. Si una copia es una bifurcación, ofrecer una identidad nueva. Nunca fusionar proyectos por nombre o por compartir un remoto.
- Permitir exportar un solo proyecto y hacer copias de todos. Incluir un manifiesto versionado, fecha, UUID, revisión de Git, inventario y huellas de integridad. Exportar en JSON versionado la memoria del grafo con sus fuentes, las conversaciones visibles conservadas por Daedalus, objetivos, decisiones, tareas, evidencias, parches pendientes, perfiles de agentes y ajustes de Project Discovery. Reconstruir los índices al importar.
- Ofrecer una opción explícita para incluir el repositorio, historial de Git, cambios preparados y sin preparar y archivos nuevos seleccionados. Mostrar qué queda fuera antes de guardar. Si se respalda solo la memoria, indicar que habrá que recuperar el código por separado. Excluir credenciales, sesiones de autenticación, permisos activos, secretos y cachés. No prometer la recuperación de conversaciones que solo conserve un proveedor externo.

#### Protección y destinos

Crear instantáneas consistentes con la API de copia de SQLite y exportar desde ellas solo los datos del alcance elegido. Mantener la base activa en el disco local. Cifrar y autenticar cada paquete antes de enviarlo al destino. Proporcionar una clave de recuperación que pueda guardarse fuera del equipo y advertir si su pérdida impediría restaurar la copia.

Empezar por carpetas locales, discos externos y carpetas sincronizadas por el usuario. Añadir después WebDAV/Nextcloud, NAS y almacenamiento compatible con S3. Distinguir una copia local de una transferencia externa confirmada. Avisar si la única copia sigue en el disco de origen.

Ofrecer copia manual y programación configurable, inicialmente cada seis horas con treinta días de retención al activarla. Validar cada paquete antes de rotar versiones. Conservar la última copia válida si falla el destino o se interrumpe la escritura. Mostrar fecha, alcance, destino y resultado de la última verificación.

#### Restauración y aceptación

Desde el primer inicio o desde Ajustes, elegir la copia, desbloquearla, comprobar integridad, versión y rutas en una carpeta temporal y previsualizar el contenido. Permitir restaurar en otra ubicación sin sobrescribir trabajo existente. Volver a autenticar los proveedores. Marcar los trabajos activos como interrumpidos y volver a comprobar la base y el parche antes de solicitar otra aprobación. No ejecutar comandos importados ni reanudar tareas automáticamente.

El [ensayo D-015](piloto/aceptacion_d015.py) simula una instalación limpia con dos proyectos del mismo nombre. Restaurar uno en otra ruta, comparar su grafo, historial y archivos con el origen y comprobar que el otro permanece intacto. Repetir la importación sin duplicados. Probar una clave incorrecta, una copia truncada, una versión incompatible, un destino desconectado y una base de Git distinta. Ningún fallo debe alterar el proyecto existente ni perder la última copia válida. Repetir entre macOS, Windows y Linux al disponer de los clientes.

### Estado actual de la aprobación

El parche D-010 ya está integrado. Los cambios parciales de esfuerzo se guardan mediante una transacción SQLite que conserva el otro rol. El [ciclo D-011](piloto/CICLO.md) incorpora planificación, delegación, compilación, pruebas, revisión, corrección acotada y decisión humana en la CLI. D-014 amplía la verificación a proyectos mixtos en macOS. El usuario marca el alcance antes de iniciar. El verificador usa una copia temporal filtrada y conserva el original hasta la aprobación. Las propuestas se identifican mediante una huella y se resuelven una sola vez por proyecto. Quedan pendientes los otros sistemas operativos, los cambios estructurales de archivos y la integración del ciclo en el chat nativo.

## 8. Hoja de ruta y criterios de entrega

### Orden de trabajo desde la CLI hasta la primera alpha

**Punto de partida · D-010 a D-016.** La CLI en macOS ya permite configurar el esfuerzo, ejecutar ciclos con revisión humana, verificar proyectos mixtos con Project Discovery y usar memoria de grafos y copias cifradas. Se probaron Claude Code con dos roles y OpenCode con Claude Code o Codex. El modo directo abre la CLI elegida. El historial de ese chat todavía pertenece al proveedor. Antigravity sigue pendiente como miembro de un equipo.

**Antes de la interfaz principal** se validaron el relevo de tres proveedores en D-019.7 y la ejecución adaptativa en D-020.5. La ventana AppKit de D-017 se conserva para diagnóstico. El cliente compartido integrará los ciclos de D-020, las herramientas de D-021 y los presupuestos de D-022 antes de la primera alpha de escritorio.

**Próximas entregas del motor en macOS.** Validar [cuotas](#aceptacion-cuotas) y [recuperación](#recuperacion-cuotas), preparar el [host](#cliente-legion) y cerrar con [aceptación y auditoría](#aceptacion-legion). Durante este tramo se priorizan las pruebas y las correcciones necesarias para conectar el cliente compartido.

#### D-017 · API local y distribución integrada · Diagnóstico validado en macOS

El [ensayo reproducible](piloto/IPC.md) y el [cliente AppKit](apps/macos/Diagnostic/main.swift) prueban el protocolo v1 con una comprobación de integridad del registro de diagnóstico. El auxiliar se distribuye dentro de la aplicación de prueba con firma local. La CLI ya gestiona objetivos de proyecto mediante el host. El host ejecuta ciclos autorizados. El chat local usa una capacidad propia. El canal de diagnóstico carece de operaciones de aprobación o ejecución de agentes.

- [x] **Contrato.** Definir en `legion-protocol` los comandos, respuestas, errores y eventos versionados. Incluir identificadores de petición, proyecto, hilo y tarea cuando corresponda, secuencia y hora. Negociar capacidades y rechazar versiones incompatibles antes de escribir.
- [x] **Primer ensayo en macOS.** Crear `legion-host` y un cliente de diagnóstico. Arrancar el auxiliar, consultar capacidades por un socket Unix privado y cerrarlo sin modelo, credenciales ni red. Usar el mismo contrato desde la CLI y la ventana mínima.
- [x] **Operación y recuperación con tareas de diagnóstico.** Probar dos clientes, dos proyectos, transmisión progresiva de eventos, cancelación, desconexión y lectura desde la última secuencia. Simular una caída y una petición duplicada. Verificar que la misma tarea solo se ejecuta una vez y que una sesión sin permiso no puede aprobar cambios.
- [ ] **Distribución por plataforma.** Comprobar el [ciclo de vida del auxiliar](#instalación-y-ciclo-de-vida-de-legion--d-017) en una cuenta limpia sin herramientas de desarrollo. Ensayar instalación, cierre en ambos modos, recuperación, actualización y desinstalación. Repetir con sockets Unix en Linux y tuberías con nombre en Windows al disponer de sus clientes. Registrar los resultados por sistema.

La aceptación del empaquetado seguirá abierta en cada plataforma hasta completar su ensayo de instalación.

#### D-017.1 · Contrato y aislamiento del transporte local

**Implementado para diagnóstico local en macOS.** El [contrato](piloto/IPC.md) distingue motor, escritorio y permisos de sesión, conserva el saludo v1 y aísla el socket Unix tras `Transport`. La CLI prueba la reanudación con `ipc --check-stream`. Las [pruebas de contrato](tests/contracts/) cubren versión, idempotencia, denegación, dos clientes, cancelación y recuperación. El permiso de diagnóstico solo reconoce tareas de prueba terminadas. No autoriza parches ni operaciones de Git. D-017.2 amplía la propiedad exclusiva a la base del proyecto. La autenticación remota queda para Legion Server. Este hito no abre puertos ni instala Legion Server.

#### D-017.2 · Operaciones de proyecto en Legion Host

**Estado en macOS.** A, B1–B5, C y D superan las pruebas locales. D-018 ha superado la aceptación local. La ventana AppKit continúa siendo un cliente de diagnóstico.

| Bloque | Estado | Qué se comprueba |
|---|---|---|
| A · Errores tipados | Hecho | `ErrorCode` conserva los códigos en `snake_case` del protocolo v1. |
| B1 · Propiedad de SQLite | Hecho | El host mantiene el bloqueo exclusivo de la base. Los comandos en frío adquieren un bloqueo compartido antes de abrirla o migrarla. |
| B2 · Estado y eventos | Hecho | SQLite confirma el cambio de estado y su evento en la misma transacción. Si el evento falla o se omite, se revierte el cambio. |
| B3 · Proyectos y objetivos | Hecho | Dos clientes pueden abrir proyectos, crear objetivos con claves de idempotencia, pausarlos, reanudarlos, cancelarlos y leer eventos por secuencia. |
| B4 · Memoria y configuración | Hecho | El host negocia por separado el acceso al grafo y a los ajustes de equipo y esfuerzo. Los datos se aíslan por proyecto. |
| B5 · CLI conectada | Hecho | La CLI usa el socket del host activo, verifica la base elegida y conserva las claves de texto al volver al modo en frío. Detecta ediciones concurrentes de la política de esfuerzo. |
| C · Permisos reales | Hecho en macOS | La sesión necesita permisos separados para aprobar y aplicar la propuesta exacta. Los permisos de diagnóstico no conceden acceso a los parches. Commit y publicación requieren sus propios permisos de D-021.3. |
| D · Recuperación con agentes simulados | Hecho en macOS | El [ciclo de dos archivos](crates/legion-cli/tests/cycle.rs) resiste desconexión, cancelación y caída del host. La reconexión lee los eventos posteriores al cursor guardado. Repetir la clave no lanza otro agente. |

**Recuperación.** Antes de aplicar, Legion simula el parche en una copia y guarda la huella del resultado esperado. Al abrir el catálogo bajo el bloqueo exclusivo, el host comprueba las operaciones pendientes. Si la huella coincide, confirma la aplicación. En caso de duda registra `operation_uncertain` y bloquea nuevas aplicaciones en ese proyecto. Un ciclo interrumpido queda como fallido. No se repiten llamadas ni escrituras automáticamente. Véase el [contrato de ciclos](piloto/IPC.md#ciclos-de-proyecto).

**Verificación.** La batería de macOS incluye 156 pruebas, 50 de ellas de contrato. Los [contratos de CLI](tests/contracts/cli.rs) usan los dos binarios locales. Los [contratos de proyecto](tests/contracts/project.rs) comprueban permisos, persistencia y conflictos entre clientes. Los [pasos de desarrollo](README.es.md#desarrollo) incluyen la compilación del workspace y las pruebas de macOS.

#### D-018 · Estado del chat local

- **D-018.1** · SQLite v8 con copia previa, historial por proyecto e hilo, borradores, referencias a adjuntos, fuentes, eventos de herramientas, bifurcación, compactación, archivo reversible y restauración en D-015. Un turno interrumpido queda registrado sin relanzarse.
- **D-018.2** · Capacidad negociada `chat` y operaciones tipadas de [ChatOp](crates/legion-protocol/src/chat.rs). La CLI con host opera por IPC. Cabra responde localmente, con clave de petición, cancelación por turno e historial paginado. [Contratos de aceptación](tests/contracts/cli.rs).
- **D-018.3** · [Streaming local](piloto/IPC.md#streaming-de-chat-local) con `thread watch ID --after SEQ`. Recuperación explícita desde la última secuencia procesada, cancelación independiente y notificación de espera sin avanzar el cursor. Los [contratos](tests/contracts/streaming.rs) prueban dos proyectos, dos lectores, desconexión y caída real del host con Cabra.
- **D-018.4** · [Chat con proveedores](piloto/IPC.md#turnos-con-proveedores-externos) en Claude Code, OpenCode y Codex. Permiso de un turno, modelo y esfuerzo explícitos, historial opcional y acotado, cancelación del grupo de procesos, transmisión de eventos y recuperación en el mismo hilo. [Contratos con ejecutables simulados](tests/contracts/providers.rs). Falta validar con cuentas reales.
- **D-018.5 · Aceptación local superada.** Los [contratos de aceptación](tests/contracts/acceptance.rs) recuperan dos proyectos desde un paquete cifrado D-015 tras retirar la instalación de origen. Verifican UUID, fuentes de una misma ruta con resultados distintos, archivo, borradores y continuación por cursor. Un hilo de 526 eventos se pagina con reinicio. El límite de 16 KiB de historial se aplica también en frío. La caída del host durante un turno externo simulado conserva el fragmento, detiene el proceso y evita repetir la petición.
- **Alcance** · Chat persistente de la CLI en macOS. El cliente de escritorio, la interoperabilidad con cuentas reales y la validación en otros sistemas siguen pendientes.

#### D-019 · Independencia del proveedor

- **D-019.1 · Contrato v1 en local.** El [catálogo tipado](crates/legion-protocol/src/providers.rs) declara por adaptador la entrega de texto, niveles de esfuerzo del chat, reanudación desde el registro, cancelación, herramientas, delegación, propuesta de ediciones, revisión y datos de consumo. El [cliente y el host](piloto/IPC.md#capacidades-de-los-adaptadores) consultan el mismo esquema. Las comprobaciones de roles se aplican al lanzamiento directo, al chat y al ciclo antes de registrar trabajo incompatible.
- **Prueba de la cabra sin red.** Los [contratos](tests/contracts/capabilities.rs) comparan un perfil de texto y otro local con herramientas bajo un nombre nuevo. Se valida la selección por capacidades sin añadir excepciones por marca. La sustitución en caliente de D-005 y la aceptación completa de D-006 siguen pendientes.
- **D-019.2 · Adaptadores conectados en local.** El chat y los ciclos fijos validan los roles y modelos de Claude Code, OpenCode y Codex. `providers ID --check` localiza la CLI en el entorno seleccionado sin consumir cuota. El identificador se valida por formato. El acceso al modelo queda sin verificar en la consulta pasiva.
- **D-019.3 · Modos locales por proyecto.** `mode plan` muestra el reparto efectivo para los ciclos compatibles. Se conserva el agente directo, el perfil nativo de Claude o un equipo parcial con ejecutor preferido. El chat persistente permite elegir explícitamente el perfil del proyecto. La participación requiere capacidad de ejecución. DeepSeek Harness se detecta como `dsh` y admite lanzamiento directo de una tarea con perfil headless, probado con simulador.
- **D-019.4 · Validación local con simuladores.** `legion relay-demo` conserva la propuesta y las evidencias del reloj tras reabrir SQLite. Los [contratos de relevo](tests/contracts/relay.rs) cubren participación, alias, claves, vistas previas y pausas por pérdida de respuesta. El chat por IPC se probó con tres CLI simuladas. El relevo de un ciclo antes de revisar se validó en D-019.7.
- **Ciclos reales.** OpenCode Go con DeepSeek V4.1 Flash Fast planificó, Codex Luna propuso un cambio y Claude Sonnet 5.5 revisó el diff tras las pruebas. [Procedimiento](piloto/CICLO.md). Un intento con aprobación humana final pendiente. No existe sustitución automática ante fallos.
- **Tokens de salida.** El adaptador genérico permite configurar `max_tokens` por entorno tanto en local como en remoto. El informe opcional de la CLI muestra los conteos que devuelve el proveedor sin calcular cuotas ni cambiar la ventana de contexto.
- **Recursos locales.** Tiempo por petición configurable, exclusión entre procesos de Legion por usuario y liberación automática de Ollama al cerrar el turno o ciclo. El bloqueo abarca la planificación, las pruebas, los reintentos y la revisión. Una terminación forzada puede impedir la descarga. Ver [configuración](README.es.md#api-compatible-con-ollama-local).
- **Ensayo local con Ollama.** Inkling 2 Mini UD-Q2_K_XL en los tres roles del ciclo Rust sintético. Verificación automática en una copia, revisión pendiente de aprobación humana y recuperación sin repetir llamadas en el mismo perfil.
- **D-013 · Paginación con Qwen4-35B-A3B.** Legion en macOS y Ollama en Proxmox mediante un túnel SSH temporal. El único modelo planificó, propuso y revisó cambios sobre una copia de `df3eb4a`. El primer ciclo agotó dos intentos por JSON inválido y un aviso de Clippy. El segundo recuperó ese aviso con `--recall paginas`. Tras otro error de formato, Qwen usó `div_ceil` y resolvió capacidad cero y singular. Tres pruebas y cuatro comandos correctos. Estado `review` en 235 s, sin aplicar cambios. Cinco llamadas, 4615 tokens de entrada y 6073 de salida, máximo 1869 de salida en una petición con límite de 4096. Se confirmó la descarga del modelo.
- **Límites del ensayo.** Inkling Q2 generó una edición de 1996 tokens que Clippy rechazó y se interrumpió el segundo intento. Haiku 5.5 completó el piloto en una compilación experimental mediante la CLI de OpenCode Go. Queda medir la fiabilidad del JSON y repetir varias veces con y sin memoria antes de atribuir mejoras al grafo o al presupuesto. El túnel solo transportó la inferencia. Legion Server sigue siendo opcional y futuro.
- **Proveedores en macOS.** Panel nativo de diagnóstico con roles, rutas, versiones bajo demanda y consulta manual de versiones estables de npm. El historial puede registrar las versiones de cada ciclo. Queda ampliar la detección a los canales de distribución de las apps contenedoras.
- **API compatible.** [Configuración local y ejemplo de Ollama](README.es.md#api-compatible-con-ollama-local). Chat persistente por mensaje final y ciclos fijos con coordinación, ejecución y revisión JSON. La participación explícita permite reutilizar la misma conexión. Sin herramientas autónomas ni detección de cuota. DeepSeek Harness queda limitado al lanzador existente.

##### Cierre de D-019

- **D-019.5 · Relevos universales en ciclos fijos.** Implementado y validado en macOS. Seleccionar coordinación, ejecución y revisión por capacidades y pertenencia al equipo. Habilitar OpenCode como ejecutor, equipos parciales, participación por proyecto o por encargo y autorrevisión identificada. Exigir consentimiento para el relevo de revisión y limitar el paquete al objetivo, diff verificado y pruebas. Probar ambos sentidos con simuladores y una ruta con OpenCode Go, Codex y Ollama.
- **Prueba real D-019.5.** Qwen4-35B-A3B en Ollama planificó, DeepSeek V4.1 Flash Fast en OpenCode Go implementó y Codex Luna revisó D-013. Se incluyó en el objetivo el aviso previo de Clippy sobre `is_multiple_of`. Un intento en 58,8 s con tres pruebas y cuatro comandos correctos. La propuesta quedó en revisión humana, sin modificar el original.
- **D-019.6 · Sustitución del coordinador en curso.** Implementado en ciclos de equipo del host sin revisor externo. Pausa al confirmar la verificación y relevo para la revisión final con permiso nuevo, equipo y base comprobados. Se conservan el plan y las evidencias en local. Ante envío incierto se bloquea la repetición. Pruebas con proveedores simulados, desconexión, reinicio y cambios de equipo. [Flujo](piloto/IPC.md#d-0196).
- **D-019.7 · Fiabilidad y aceptación.** Validado en macOS. El motor conserva el plan del equipo al corregir la implementación y acota la recuperación al presupuesto de intentos. Distingue JSON inválido, contexto agotado, generación truncada, espera agotada y cuota. D-005 con adaptador simulado sin red y D-006 con equipos parciales. [Relevo real](piloto/CICLO.md#d-0197) tras reiniciar el host con OpenCode Go, Codex y Qwen4. La revisión quedó pendiente de decisión humana. La delegación dinámica corresponde a D-020.

#### D-018 a D-022 · Entregas y pruebas de aceptación

| Caso | Entrega | Prueba decisiva |
|---|---|---|
| **D-018 · Chat persistente** | Hilos locales, mensajes progresivos, adjuntos, herramientas, fuentes y contexto autorizado. Retomar, bifurcar y compactar. Incluir las conversaciones locales en D-015. | Cerrar a mitad de una respuesta, volver a conectar y recuperar el hilo sin duplicados. Restaurarlo en una instalación limpia, comprobar sus fuentes y el aislamiento entre proyectos de D-004. |
| **D-019 · Independencia del proveedor** | Un contrato de capacidades para OpenCode, Claude Code, Codex, Antigravity y API genérica. Modos directo y equipo, coordinación exclusiva o participativa y relevos autorizados. | Superar D-005 con la cabra sin red y D-006 con equipos parciales. Cambiar de coordinador sin repetir acciones ni compartir contexto sin permiso. Validar cada rol antes de ofrecerlo. |
| **D-020 · Objetivos autónomos** | Convertir la cola persistente en un bucle de `/goal` con subtareas, dependencias, puntos de recuperación, presupuestos y límites de reintentos. | Ejecutar D-009, pausar, reiniciar y continuar sin repetir pasos. Detener ante falta de progreso, agotamiento del presupuesto o efectos inciertos. Pedir aprobación final antes de aplicar. |
| **D-021 · Herramientas y permisos** | Archivos, apertura externa, escritura segura, Git, terminal PTY o ConPTY, procesos y adaptador simulado de Computer Use. | Superar D-007 y D-008 sin mezclar proyectos. Comprobar que aplicar, preparar, confirmar y publicar son decisiones separadas. Denegar Computer Use produce cero acciones. Verificar cero telemetría con agentes simulados. |
| **D-022 · Instancias y cuotas** | Ventanas de cinco horas y límites largos, concurrencia y reservas por cuenta. Requisito de la autonomía 24/7 opcional. Distinguir datos observados, estimados, caducados y desconocidos. | Dos instancias comparten una reserva y una tercera cuenta mantiene la suya. Pausar antes de agotar la reserva y comprobar que actualizar el contador no consume inferencias. |

#### D-021 · Herramientas y permisos por proyecto

| Entrega | Estado y criterio |
|---|---|
| D-021.1 · [Archivos locales](piloto/ARCHIVOS.md) | Motor y CLI en macOS. Listado paginado, lectura y guardado de textos pequeños. Permisos por raíz y sesión. Se comprueba la revisión antes de sustituir el archivo. Pruebas parciales de D-007 y D-008 con dos proyectos y un índice Git real. |
| D-021.2 · [Git de lectura](piloto/GIT.md) | Host y CLI en macOS. Permiso por raíz, rama y HEAD, estado y diferencias paginadas. Se separan HEAD → índice e índice → copia de trabajo. Verificado en repositorios temporales y en Daedalus sin modificar el índice. |
| D-021.3 · [Operaciones Git](piloto/GIT.md#d-0213) | Host y CLI en macOS. Preparar, retirar, confirmar el índice y publicar en origin requieren permisos distintos de un intento y revisión previa. Validado con un remoto local, rechazo de historiales divergentes y hooks. Queda probar autenticación de red y la pestaña del cliente. |
| D-021.4 · [Terminal y procesos](piloto/TERMINAL.md) | PTY del host y cliente de diagnóstico en macOS. Entrada y salida acotadas, tamaño, interrupción, procesos por sesión y cierre al desconectar. Panel común en M3.5. Pendientes el selector de copias de tareas, la validación en Linux y ConPTY en Windows. |
| D-021.5 · [Acciones de escritorio](COMPUTER_USE.md#d-0215) | Host y CLI en macOS. Permisos separados para abrir y revelar, verificados con `--dry-run`. Simulador de Reloj en memoria con pausa, parada, límites y comprobación de resultados. Denegar produce cero pasos y mantiene disponible el chat. Quedan la validación visual, el selector de aplicaciones y los adaptadores de Windows y Linux. |
| D-021.6 · [Aceptación](piloto/ACEPTACION.md) | Motor y CLI verificados en macOS con dos proyectos, permisos, Git, PTY y caída durante el chat. Sin salidas IP observadas con Cabra. Pendientes los destinos de proveedores reales y la parte visual de D-007 y D-008 en el cliente común. |

<a id="aceptacion-cuotas"></a>
#### D-022.5 · Reproducción de fallos y aceptación de cuotas

Registrar la revisión probada, el resultado esperado y el observado. Separar defectos reproducibles, riesgos por medir y funciones ya previstas. Repetir la aceptación de perfiles después de D-022.6.

D-022.4 comprobó la pausa y la reanudación con un proveedor simulado. Falta validar la gestión automática de `/goal` con cuentas reales. Registrar por proveedor qué se observó en vivo, qué se simuló y qué capacidades siguen sin poder verificarse.

- [ ] Consultar `/usage` sin invocar un modelo. Ejecutar un objetivo con presupuesto acotado y comprobar la pausa y la reanudación sin forzar el agotamiento de la cuenta.
- [ ] Repetir con cuentas autenticadas la prueba local de la última reserva. En el ensayo simulado, dos proyectos comparten perfil y solo uno obtiene la plaza. Un tercer proyecto con otra cuenta simulada del mismo adaptador conserva su saldo. Queda validar dos cuentas del mismo proveedor.
- [ ] Generar consumo fuera de Legion y actualizar la lectura. Al cambiar de cuenta, invalidar los datos anteriores. Si el proveedor impide identificar la cuenta, indicar la limitación y suspender la ejecución automática hasta confirmar el perfil.
- [x] Repetir con reloj simulado el reinicio de la ventana corta mientras la larga sigue agotada. Verificar que la tarea espera y se reanuda una sola vez cuando ambas lo permiten. Cubierto por `first_use_does_not_refill_the_week` y `quota_restart_once`.

<a id="recuperacion-cuotas"></a>
#### D-022.6 · SQLite, reservas y recuperación

- [x] Reproducir la caída durante una llamada y permitir que el operador [reconcilie la reserva](piloto/CUOTAS.md#reconciliar) sin reenviar la tarea ni devolver saldo sin evidencia. Rechazar claves antiguas y reservas activas.
- [x] Registrar un límite antes de la primera lectura de cuota sin depender de una consulta previa a la caché.
- [x] Consolidar el catálogo con el esquema 9. Probados catálogos nuevos, parciales, completos y con referencias rotas, copia previa y restauración. Índice parcial por fecha de reanudación.
- [ ] Medir contención y durabilidad con la carga de dos proyectos antes de cambiar el modo de diario de SQLite. Se conserva el actual.
- [x] Separar la configuración de Codex de su cuenta con una huella por catálogo. Probados perfiles independientes, alias de una cuenta entre proyectos, pausas por identidad ausente o distinta y saldos separados con datos simulados.
- [ ] Validar en vivo ventanas y cambios de cuenta. Definir retención del historial y añadir otros adaptadores solo cuando permitan identificar la cuenta de forma fiable.
- [x] Probar la pausa justo antes de la revisión y una caída tras continuar un objetivo. Conservar el trabajo verificable y pedir intervención cuando el efecto anterior sea incierto.

<a id="cliente-legion"></a>
#### D-023 · Preparación de Legion para el cliente de escritorio

##### D-023.0 · Separación de CLI, ejecución y host

- [x] Compartir adaptadores y ejecución en `legion-runtime` y transporte local en `legion-client`. La app de diagnóstico incluye únicamente el host. Probados chat y ciclo en procesos aislados sin la CLI junto al host.
- [x] Comparar la conversión del contexto de ciclo y el contrato de CLI y protocolo para memoria por proyecto, errores, duplicados y cancelación. Ver [pruebas](tests/contracts/project.rs).

##### D-023.1 · Concurrencia entre proyectos

- [x] Medir la creación de un objetivo en B mientras A inspecciona un proveedor simulado. Las comprobaciones de proveedores, la preparación de parches y el cálculo de la base de Git en ciclos activos se realizan fuera del bloqueo del catálogo. Se vuelven a validar las revisiones antes de escribir.
- [x] Probar saturación, desconexión y fallo de cuatro trabajadores. B termina su turno y A recibe un error recuperable y puede reintentar. Ver [pruebas y límites](piloto/IPC.md#concurrencia).

##### D-023.2 · Cliente persistente y permisos dinámicos

Validado en macOS con el [cliente de diagnóstico](piloto/IPC.md#sesion-persistente) y contratos sobre sockets Unix. La sesión que arranca el auxiliar controla los permisos. Una reconexión conserva los datos. Desde D-024.16 el lanzador puede recuperar el control con una prueba nueva. Los permisos anteriores caducan al desconectar. El host conserva la propiedad de SQLite y de la cola.

- [x] Arrancar el auxiliar desde el cliente o conectar con el proceso existente. Probar el cierre junto con la app y la continuidad en segundo plano cuando el usuario la habilite.
- [x] Solicitar y revocar permisos durante la sesión sin reiniciar el host. Restringirlos por proyecto y operación. Comprobar que un cliente sin autorización no puede concederse permisos, aprobar, aplicar, confirmar ni publicar.
- [x] Exponer por el protocolo las capacidades disponibles, los estados de tareas, los motivos de espera y los errores tipados que necesita la interfaz.
- [x] Desconectar el cliente durante una tarea y recuperar el hilo y los eventos desde `last_seq`. Verificar que el trabajo continúa sin duplicar llamadas ni recuperar permisos caducados.

<a id="aceptacion-legion"></a>
#### D-024 · Aceptación integral del motor

[Ensayo reproducible](piloto/d024/README.md) y [resultados en macOS arm64](piloto/d024/RESULTADOS.md). Ejecución local sobre dos proyectos con OpenCode, Codex y Claude Code simulados.

- [x] Validar planificación, delegación paralela, ejecución, pruebas, revisión y decisión automática. Verificar aplicación única en el proyecto correcto y rechazo sin alterar las fuentes.
- [x] Decisión humana verificada en una ronda separada. A se aplicó una sola vez y B se rechazó sin modificar sus archivos.
- [x] Interrumpir el host durante una espera por cuota y durante una tarea activa. Recuperar los pasos seguros, detener los de resultado incierto y comprobar que cancelar un proyecto deja operativo el otro.
- [x] Revisar conexiones y registros con simuladores. Separar el contrato con bloqueo de red del muestreo durante los ciclos de carga.
- [x] [Observar el tráfico de dos turnos reales](piloto/d024/RESULTADOS.md#trafico-real) con Codex y OpenCode Go. Sin conexiones IP observadas en los procesos de Legion. Se documentan por separado los destinos de los ejecutables externos y los límites del muestreo.
- [x] Medir memoria, CPU, procesos y descriptores durante 50 rondas y 100 lecturas adicionales. Comparar con el reposo inicial y registrar las limitaciones de la medición.

#### D-024.1 · Segunda auditoría independiente

- [x] Preparar la revisión local en macOS. Comprobar [esperas y desconexiones](piloto/IPC.md#d-0241--esperas-y-desconexiones), cancelación con entrada bloqueada, credenciales, guardado de archivos y [recuperación de copias v1 y v2](piloto/PORTABILIDAD.md). El ensayo incluye un fallo de publicación simulado y la restauración repetida de un repositorio con cambios preparados y pendientes.

- [x] Revisión independiente de `a37d69a`. Resultado condicionado para el motor local en macOS arm64. Se detectaron diez puntos, uno alto, dos medios y siete bajos. Se reprodujeron el bloqueo de parches y el fallo del piloto D-014. Las entregas siguientes fijan los criterios para cerrar cada punto.

#### D-024.2 · Reconciliación segura de parches

- [x] AUD-001. [Inspeccionar un intento incierto](piloto/IPC.md#reconciliacion) después de un error o reinicio sin ejecutar el parche otra vez. Registrar el resultado completo una sola vez. Si sigue la base original, retirar la aprobación y volver a revisión.
- [x] Ante cambios parciales o externos, conservar los archivos y bloquear las aplicaciones de ese proyecto hasta resolver el intento. Vincular la confirmación al proyecto, al intento y al contenido observado. Exigir permiso de aplicación en el host. Rechazar decisiones obsoletas.
- [x] Verificar la actualización atómica de estado, evento e intento. Probar reinicio, fallo de registro, permisos, aislamiento y aplicación única de una segunda propuesta independiente.

#### D-024.3 · Memoria y reloj al reanudar

- [x] AUD-002. [Recuperar los hechos autorizados](piloto/IPC.md#memoria-reanudacion) al continuar manualmente, incluso tras reiniciar. Verificar la huella de la selección ordenada, incluida la vacía. Mantener el ciclo en pausa si cambia el contexto o falta la huella de una consulta anterior.
- [x] AUD-005. Propagar los fallos de arranque del reloj con `clock_start_failed`. Verificar con agentes simulados que al iniciar, continuar o cambiar de coordinador el host registra el fallo y detiene el ciclo antes de invocar al agente.

#### D-024.4 · Discovery, conexiones e identidades

- [x] AUD-003. El [piloto D-014](piloto/DISCOVERY.md) distingue un comando prohibido de un ejecutable permitido ausente y comprueba los tres modos con el binario de distribución.
- [x] AUD-004. El host devuelve [`connection_limit`](piloto/IPC.md#limite-sesiones) al superar 32 sesiones. La prueba cubre clientes con y sin saludo y la recuperación de capacidad sin reiniciar.
- [x] AUD-006. CLI e IPC normalizan los perfiles de equipo y el ejecutor predeterminado antes de guardarlos. Los contratos verifican espacios, mayúsculas, selección, persistencia y rechazo de candidatos sin permiso.

#### D-024.5 · Operación prolongada y proveedores

- [x] AUD-007. Limpiar los bloqueos de chat en Unix al terminar de escribir y recuperar los residuales sin interrumpir turnos activos.
- [x] AUD-008. Distinguir HTTP 429 y estados estructurados de cantidades o identificadores en texto. Verificar el tratamiento de `Retry-After`.
- [x] AUD-009. Probar en Unix la terminación de los descendientes del grupo del proveedor al vencer el plazo, exceder la salida o cancelar el ciclo. Ver [cobertura y límites](piloto/d024/README.md).
- [x] AUD-010. [Comparar dos series de 50 rondas](piloto/d024/RESULTADOS.md) con y sin 20.000 hechos iniciales. Registrar RSS, procesos y descriptores. La causa del crecimiento de memoria sigue sin atribuirse.

#### D-024.6 · Aceptación local y automatización

- [x] Documentar la [aceptación local en macOS arm64](piloto/d024/README.md) con Gitleaks y automatizar mediante [accept.sh](piloto/d024/accept.sh) el formato, Clippy, la compilación con Cargo.lock, las pruebas con `--include-ignored` y los pilotos D-014, D-015, D-016 y D-024.
- [x] Repetir las diez regresiones en el candidato `c12c8e0` y registrar [resultados locales, riesgos y alcance](piloto/d024/RESULTADOS.md#d0246). Pasaron 275 pruebas y los cuatro pilotos.
- [x] Adoptar la aceptación local como criterio de integración. Registrar la revisión, el entorno y los resultados. La automatización en la nube queda aplazada.

#### D-024.7 · Aislamiento de memoria y recuperación de copias

- [x] Mantener la selección y el orden del contexto de A al cambiar la frecuencia de términos en B. Comprobar límites de uno y dos resultados y reanudación tras reiniciar el host. Un cambio relevante en A debe seguir bloqueando la continuación.
- [x] Registrar como interrumpidos los ciclos en cola, activos o pausados al importar sin punto de continuación. Conservar su historial, exigir una clave nueva y evitar reactivar temporizadores de cuota o permisos. Mantener las pausas manuales y la revisión de parches con aprobación renovada.
- [x] Validar el ciclo con agentes simulados y la restauración cifrada repetida, incluida una pausa por cuota. Medir la búsqueda sobre 15 000 hechos.

En macOS arm64 pasaron formato, Clippy, 276 pruebas y los cuatro pilotos con cinco rondas de carga. Las consultas de D-016 dieron medianas de 10,67 y 32,72 ms. FTS5 selecciona coincidencias y cada término aporta dos puntos por origen y uno por relación o destino, con desempate por identificador descendente. Si cambia el contexto de una pausa anterior a la actualización, se mantiene el control de conflicto.

#### D-024.8 · Procesos y detección de cuotas

- [x] Unificar el cierre de procesos propios y sus descendientes ante cancelación, respuesta inválida y tiempo agotado en chat y consulta de versiones. Verificar que ningún hijo escribe tras el cierre y que los procesos independientes siguen activos.
- [x] Asociar `Retry-After` al bloque HTTP correspondiente. Probar un 503 seguido de un 429 con esperas distintas, un 429 sin cabecera y un diagnóstico de configuración que menciona una comprobación de cuota satisfactoria.

Validado en macOS arm64 con proveedores simulados. Pasaron 279 pruebas incluidas las de grupos Unix, Clippy, formato, compilación y los cuatro pilotos con cinco rondas de carga. El chat y la consulta de versiones comparten la gestión de procesos de los ciclos. Véanse [cierre de proveedores](piloto/IPC.md) y [pausa y recuperación](piloto/CUOTAS.md#pausa-y-recuperación).

#### D-024.9 · Adjuntos del chat y aceptación definitiva

- [x] Distinguir [referencias locales de contenido compartido](piloto/IPC.md#adjuntos-en-el-chat-en-vivo) en el contrato de chat. Mostrar una vista previa del contexto y exigir autorización explícita. Verificar con un proveedor simulado que un archivo de prueba solo llega cuando se autoriza.
- [x] Repetir las regresiones y los cuatro pilotos en macOS arm64 sobre el árbol Git `16d9f143b760305af887ec4811e5a85b8eee11e8`. Pasaron 281 pruebas. Con 20 000 hechos y 50 rondas se aplicaron 50 objetivos, se rechazaron 49 y se canceló uno en 122,46 s. Integridad SQLite correcta y un proceso en reposo tras 100 lecturas.

#### D-024.10 · Auditoría híbrida independiente antes de M3

Se revisó el candidato `2d7ecdf487778340b56c20680d0b8bca1a68d9a4` en un clon independiente de macOS arm64. Los modelos usados para la revisión no son dependencias de Legion.

| Bloque | Auditor | Pregunta de aceptación |
|---|---|---|
| A | GLM-5.3 Fast | ¿Puede el cliente de M3 operar por protocolo sin duplicar la lógica del motor ni acceder a SQLite en vivo? |
| B | GLM-5.3 Fast | ¿Terminan correctamente el trabajo y sus procesos al cancelar, cerrar o perder el host, preservando los demás proyectos? |
| C | GLM-5.3 Fast | ¿Son coherentes las transacciones, el historial y la memoria tras un reinicio o una restauración? |
| D | GLM-5.3 Fast | ¿Se respetan permisos, ámbito del proyecto y consentimiento al compartir contexto? |
| E | Hydrogen | ¿Qué comportamientos importantes carecen de pruebas o de aserciones suficientes? |
| F | Hydrogen | ¿Coinciden las capacidades declaradas con la ejecución, los relevos y las pausas de cuota? |
| G | Hydrogen | ¿Qué promesas de los README y del plan están respaldadas por la versión auditada? |

- [x] Completar los siete informes locales. Guardar avances por comprobación, con alcance pendiente, archivos y líneas, pruebas, limitaciones y confianza. Usar datos temporales y proveedores simulados. Mantener el candidato intacto y los informes fuera del repositorio público.
- [x] Consolidar con Astra una vez cerrados los bloques. Agrupar por causa, reproducir los hallazgos con pruebas locales y distinguir fallos confirmados, hipótesis y lagunas de cobertura. Registrar desacuerdos y emitir veredictos separados para la alpha del motor y el inicio de M3.
- [x] Corregir y volver a probar los fallos críticos y altos antes de la alpha. Evaluar individualmente los medios con una decisión documentada y pasar los menores al backlog. Si queda un riesgo grave sin verificar, identificar la prueba pendiente antes de decidir. Limitar la siguiente revisión a las correcciones y sus regresiones.

#### D-024.11 · Contabilidad y admisión de cuotas

- [x] Distinguir las reservas previas al envío de las revisiones realizadas. Probar estancamiento, reinicio y coste local.
- [x] Validar fuentes e instancias de los participantes antes de planificar y al reanudar. Mantener el control de identidad por llamada.
- [x] Preservar el plazo de HTTP 429 y el tipo de error en API y CLI. Ante un plazo ambiguo, mantener la pausa sin reintento automático.

Validación local en macOS arm64 con 287 pruebas superadas, incluidas las ignoradas por defecto. Los proveedores fueron simulados.

#### D-024.12 · Recuperación, cancelación y adjuntos

- [x] Cerrar el grupo del proveedor al perder un worker bloqueado en chat o ciclos (f3e0c27).
- [x] Verificar el fin de los procesos y el estado del objetivo tras caída o cancelación, antes de liberar simuladores. Comprobar la descarga de Ollama al cancelar.
- [x] Probar varios adjuntos, caracteres escapados y límites de trama, sin truncar el consentimiento. Mantener las pruebas ignoradas en la aceptación local.

Validación local en macOS arm64 con 290 pruebas y cinco rondas del piloto de dos proyectos con 20.000 recuerdos sintéticos. Se verificó la orden de descarga con un simulador HTTP local, incluido el bloqueo hasta la respuesta. Las 50 rondas de aceptación quedan para D-024.14.

#### D-024.13 · Permisos, restauración y mantenimiento

- [x] Unificar la lectura acotada de permisos de CLI, comprobar la paridad de objetivos en frío y en vivo y reforzar los avisos al compartir archivos.
- [x] Informar al restaurar la delegación manual y exigir confirmación para reactivar la automática. Usar perfiles temporales en las pruebas.

Validación local en macOS arm64 con 295 pruebas y el piloto de restauración cifrada D-015. La CLI limita la línea de permiso a 64 bytes. Se comprobó el guardado con contenido posterior al permiso, la paridad de los ocho estados de objetivos y la reactivación explícita de la delegación tras restaurar.

#### D-024.14 · Documentación y candidato de la alpha

- [x] Alinear ambos README, ayuda de CLI y plan con los adjuntos, permisos, modos y plataformas realmente validados. Documentar las limitaciones de verificación asistida y Computer Use.
- [x] Revisar las regresiones, ejecutar Gitleaks y repetir en macOS arm64 la aceptación local con 50 rondas sobre el candidato final. Decidir por separado la publicación del motor y el inicio de M3.

**Resultado.** 295 pruebas y los cuatro pilotos superados. En 50 rondas con dos proyectos y 20.000 hechos sintéticos se aplicaron 50 propuestas, se rechazaron 49 y se canceló una. Las 50 reaplicaciones se denegaron.

Esta aceptación corresponde al candidato de D-024.14 en macOS arm64 con proveedores simulados. Las correcciones posteriores requieren una nueva ejecución sobre el candidato final. Legion sigue en `0.1.0-dev`. Computer Use real, clientes de otros sistemas y validación del escritorio conservan sus propios criterios.

<a id="revision-cruzada"></a>
### Revisión cruzada · Condiciones para integrar M3

Las correcciones de D-024.15 a D-024.23 superaron la aceptación local. M3 puede conectar la interfaz unificada al host mediante el protocolo. Mantener el aislamiento de proyectos, renovar los permisos al reconectar y solicitar consentimiento para los adjuntos. Conservar pruebas de regresión para cada cambio.

#### D-024.15 · Identidad y aislamiento de proyectos · P0

- [x] Separar el UUID portable de la identidad local de la carpeta. Una ruta reutilizada, una carpeta trasladada o una entrada histórica sin verificar requieren una decisión explícita. Conservar ambos historiales al separar proyectos.
- [x] Exigir una selección válida para operar sobre un proyecto. Tras una selección fallida, impedir escrituras sin dueño. La recuperación debe devolver la selección previa incluso si falla.
- [x] Probar reapertura normal, traslado, reemplazo con el host activo y tras reiniciarlo, dos clientes y dos proyectos, migración desde v9 y restauración en otro perfil. Un parche ya autorizado tampoco puede seguir a una carpeta sustituida.

**Validación local.** En macOS arm64 pasaron 305 pruebas, incluidas las 90 de contrato, y los cuatro pilotos. Las cinco rondas de D-024 con dos proyectos y 20.000 hechos sintéticos terminaron con cinco propuestas aplicadas, cuatro rechazadas y una cancelada. Se usaron perfiles temporales y proveedores simulados.

**Operación local.** El esquema 10 conserva los UUID existentes y guarda una copia previa a la migración de catálogos anteriores. La primera apertura de una entrada heredada requiere confirmación. Con el host cerrado, `legion backup links` muestra rutas, UUID y estado. Usa el mismo `--db` si elegiste un catálogo personalizado.

| Decisión | Comando |
|---|---|
| Confirmar la carpeta actual y conservar el historial | `legion --project RUTA backup bind UUID` |
| Localizar el original en otra carpeta | `legion --project NUEVA_RUTA backup move UUID` |
| Empezar con otro UUID y conservar el anterior separado | `legion --project RUTA backup separate UUID` |

El identificador local queda en SQLite. El paquete portable lleva el UUID y la restauración comprueba la carpeta de destino. Las copias `--all` requieren resolver previamente las entradas pendientes, incluidas las separadas. Un proyecto verificado puede exportarse por separado.

#### D-024.16 · Permisos dinámicos y recuperación del controlador · P0

- [x] Renovar y revocar permisos mínimos por proyecto y operación en un mismo host. Recuperar el control tras desconexión y durante trabajo en segundo plano, sin heredar privilegios de otra sesión.
- [x] Con dos proyectos, probar lectura y edición, terminal, preparar y retirar cambios de Git, dos turnos de chat externo, ejecución de ciclo y rechazo. Verificar que la sesión anterior pierde acceso y las capacidades anunciadas coinciden con las autorizadas.

**Contrato v1.** El [controlador local](piloto/IPC.md#sesion-persistente) recibe una credencial de un uso por tuberías privadas. Puede renovarla sin reiniciar Legion. La rotación invalida el socket anterior y las pruebas pendientes. Cada autorización se limita a un proyecto, una raíz verificada y una operación durante un máximo de 60 segundos. El estado separa los permisos solicitables de las acciones autorizadas. Los permisos estáticos de la CLI siguen disponibles.

**Validación local.** Pasaron 310 pruebas en macOS arm64, incluidas 94 de contrato. El diagnóstico Swift recuperó el control y el cursor del chat en el mismo proceso, con el permiso anterior descartado. Con el planificador activo, consultar el estado a mitad del plazo no prolongó la autorización. Las cinco rondas de D-024 con 20.000 hechos sintéticos y proveedores simulados terminaron con cinco propuestas aplicadas, cuatro rechazadas y una cancelada.

#### D-024.17 · Contrato de objetivos, progreso y acciones · P0

- [x] Permitir que un cliente sin caché recupere UUID, texto completo, hilo, fase, progreso, último cursor, motivo de espera y acciones disponibles de cada objetivo.
- [x] Distinguir pausa manual, espera programada por cuota, envío incierto, revisión y cancelación. Reconectar durante cada fase y comprobar que un objetivo cancelado nunca ofrece reintento.

**Contrato v1.** La [ficha de objetivo](piloto/IPC.md#objetivos-recuperables) se recupera mediante `goal_status`. Incluye el tipo de encargo, UUID portable, hilo opcional, fase, programación, progreso y acciones. La sesión distingue las acciones válidas para esa fase de las que tiene autorizadas. El cliente completa el texto por páginas UTF-8 y recupera los eventos posteriores al cursor. Un envío incierto queda bloqueado. Solo el planificador activo puede anunciar la siguiente comprobación de cuota.

**Persistencia.** El esquema 11 guarda el UUID de objetivo y el hilo en la misma transacción que el alta. Las nuevas copias portables conservan los vínculos. La migración asigna UUID a las entradas anteriores y deja sin asignar el hilo de origen desconocido. Los proyectos ya verificados en el esquema 10 conservan su vínculo de carpeta.

**Validación local.** En macOS arm64 pasaron 315 pruebas, incluidas 97 de contrato. El cliente recuperó un objetivo heredado de 8.001 bytes en cuatro fragmentos. Cuatro lectores abrieron 160 conexiones durante 101 transiciones y comprobaron que los estados, eventos, cursores y acciones coincidían. Los cinco pilotos locales incluyeron el diagnóstico Swift y cinco rondas de D-024 con 20.000 hechos sintéticos. Se aplicaron cinco propuestas, se rechazaron cuatro y se canceló una.

#### D-024.18 · Cuotas y memoria al reanudar · P0

- [x] Comparar un ciclo de tres llamadas con otro pausado repetidamente antes del envío. Ambos mantienen el mismo presupuesto. Conservar el cargo de un envío incierto y evitar repetirlo automáticamente.
- [x] Distinguir entre ausencia de consulta, búsqueda sin coincidencias y resultados fijados. Si la memoria cambia de cero a uno o de uno a dos resultados durante la espera previa a la planificación, detener la reanudación antes de enviar contexto diferente.

**[Presupuesto y memoria](piloto/CUOTAS.md#reanudacion-segura).** El host guarda la autorización de envío, la reserva, el contador y los eventos en una transacción. Si gana la pausa, solo persiste la pausa. Un rechazo del proveedor cuenta como intento. Tras una caída con envío incierto, reconciliar la instancia conserva el cargo y mantiene el objetivo bloqueado.

Con `--recall`, Legion fija la huella de la selección incluso si se obtuvo una lista vacía. Si al reanudar no puede reproducir esa selección, el objetivo pasa a `quota_hold` con motivo `memory_conflict` y sin próxima comprobación automática.

**Validación local.** En macOS arm64 pasaron 318 pruebas, incluidas 97 de contrato. Con proveedores simulados, un ciclo continuo y otro con dos pausas y dos reinicios consumieron tres intentos cada uno. Un fallo al insertar el evento de cuota revirtió toda la operación. Los cambios de cero a uno y de uno a dos resultados se detuvieron antes de planificar, sin consumir intentos.

#### D-024.19 · Transporte IPC, adjuntos y archivos grandes · P0 para chat y P1 para el resto

- [x] Medir el mensaje completo serializado, incluidos metadatos y escapes. Con historial con comillas y dos adjuntos de 7.800 bytes cada uno, comparar lo mostrado, lo autorizado y lo enviado. Ante exceso, fragmentar o rechazar antes del envío sin truncar ni desconectar al cliente.
- [x] Probar lectura y guardado con rutas largas y paginar cuotas agregadas con seis perfiles simulados de veinte ventanas. Mantener el orden y la continuidad de la sesión.

**[Transporte paginado v1](piloto/IPC.md#paginas-ipc).** La CLI y el host negocian páginas para chat externo, archivos y cuotas. Miden el JSON completo y mantienen cada trama dentro de 16 KiB. El host reconstruye la petición antes de validar permisos y ejecutar la operación. La aplicación recibe un documento, una vista previa o un informe de cuotas completo. El límite de texto del editor es de 128 KiB y el de cada adjunto sigue en 8 KiB.

**Validación local.** En macOS arm64 pasaron 323 pruebas, incluidas 99 de contrato. El prompt recibido por OpenCode simulado coincidió byte a byte con la vista previa autorizada. Alterar un adjunto invalidó la confirmación. Con una ruta de más de 660 bytes se guardaron y leyeron 128 KiB de texto y se rechazó el exceso en la misma sesión. Las 120 ventanas de seis perfiles llegaron en orden. Los binarios de D-024.18 y D-024.19 interoperaron en ambas direcciones con mensajes de una trama.

#### D-024.20 · Recuperación independiente y cierre de procesos · P1

- [x] Aislar una incidencia local de un fallo general de SQLite. Un recibo dañado en A debe permitir arrancar y operar en B sin repetir trabajo incierto.
- [x] Simular un fallo transitorio al cerrar una ejecución. Reconciliar proceso, estado, evento y reservas sin actividad fantasma ni doble ejecución.

**[Recuperación y cierre](piloto/IPC.md#recuperacion-independiente).** Si el recibo de una aplicación pendiente falta, es ilegible o ya no coincide con la aprobación, el host mantiene el intento bloqueado y registra `receipt_unavailable` una sola vez. Otros proyectos siguen operativos. Los fallos de SQLite durante la recuperación se propagan.

Cuando termina el proceso, el host guarda el tiempo, el último cargo, el resultado y sus eventos en una transacción. Los reintentos de cierre reutilizan el resultado local. Una cancelación durante la espera prevalece. Si el host cae entre intentos, el envío incierto queda bloqueado hasta la intervención del usuario.

**Validación local.** En macOS arm64 pasaron 327 pruebas, incluidas 100 de contrato. Dos reinicios conservaron el bloqueo del recibo dañado en A y permitieron crear objetivos en B. Al abortar la escritura del evento de revisión se revirtió también la liquidación de cuota. La recuperación produjo una sola revisión. Al interrumpir el host durante el reintento de escritura y presentar la misma clave tras dos arranques, se conservaron las tres llamadas originales y un único evento de pausa.

#### D-024.21 · Chat, borradores, errores e instancias · P1

- [x] Proteger borradores con revisión y conflicto explícito ante escrituras tardías. Distinguir respuesta completa, límite de longitud y error tipado conservando la causa.
- [x] Aislar una instancia incompatible y permitir consultar las demás. Distinguir una mutación confirmada de un fallo al refrescar la lista para evitar repetir la operación.

**[Chat e instancias](piloto/IPC.md#chat-instancias).** Cada guardado valida y sustituye la revisión del borrador dentro de una transacción. Si otra ventana se adelantó, el cliente recibe `draft_conflict`. Cuando se envía el borrador, Legion lo vacía y cambia su revisión junto con el mensaje. La restauración portable conserva el contenido y genera una revisión local nueva.

Solo las respuestas `completed` entran en el historial del siguiente turno. `truncated` conserva los fragmentos disponibles y `failed` registra una causa tipada sin guardar el diagnóstico del proveedor. El registro de instancias señala configuraciones incompatibles por fila y mantiene visibles las reservas. Si el cambio quedó guardado y falla la actualización, `instances_committed` permite repetir solo la consulta.

**Validación local.** En macOS arm64 pasaron 334 pruebas, incluidas 103 de contrato. El traslado cifrado de dos proyectos mantuvo los hilos y rechazó un guardado con la revisión de origen. En 20 rondas, dos procesos de la CLI intentaron guardar sobre la misma revisión. En cada ronda se guardó una sola edición, la otra recibió `draft_conflict` y la lectura posterior coincidió con el texto y la revisión aceptados. Un reinicio y un envío tampoco permitieron recuperar una revisión obsoleta. Las pruebas con proveedores simulados conservaron el texto parcial y distinguieron el límite de longitud, la falta de cierre y el error de cuota. Otra prueba provocó un fallo al leer las reservas después de confirmar un alta. La consulta posterior mostró la instancia registrada una sola vez.

#### D-024.22 · Project Discovery y compatibilidad · P1

- [x] Distinguir fallos esperados de pruebas efectivamente superadas en `unittest`. Mostrar por componente qué comandos aportan verificación y advertir si un comando manual tiene alcance desconocido.
- [x] Probar un proyecto mixto y un workspace en el que `rustfmt` deba respetar la edición heredada del paquete.

**[Evidencia por componente](piloto/DISCOVERY.md#evidencia).** El plan clasifica cada comando. El resultado identifica qué comando aportó cada recuento y cuáles fueron auxiliares o de alcance desconocido. Un plan manual sin pruebas reconocibles en un componente se bloquea antes de ejecutar los comandos. `unittest` descuenta omisiones y fallos esperados. El ciclo consulta la edición efectiva del paquete con los metadatos de Cargo y la reutiliza al formatear en otra copia temporal.

**Validación local.** En macOS arm64 pasaron 337 pruebas, incluidas 103 de contrato. El piloto mixto acreditó dos pruebas de Node, dos de Python y una de Rust en los tres modos. Una omisión y un fallo esperado juntos dejaron de producir un falso positivo. El ciclo con agentes simulados corrigió los tres lenguajes y llegó a aprobación pendiente. Una prueba independiente formateó y verificó dos paquetes del mismo workspace, uno con edición 2021 heredada y otro con 2024 explícita.

#### D-024.23 · Mantenimiento, copias, Git y estabilidad prolongada · P2

- [x] Coordinar el cierre del planificador con las copias en frío. Probar trabajos temporales concurrentes y medir la lectura de copias históricas.
- [x] Conservar la causa de los errores de Git, incluido el bloqueo del índice. Aclarar el comportamiento de cursores de diagnóstico futuros y medir la latencia de B mientras A bifurca un historial de 30.000 eventos.

**[Mantenimiento y diagnóstico](piloto/IPC.md#mantenimiento).** El planificador conserva las esperas automáticas autorizadas y termina antes de liberar el perfil. Una [copia](piloto/PORTABILIDAD.md) solo recoge trabajos abandonados si puede bloquear su marca. La revisión de [Git](piloto/GIT.md) distingue un índice ocupado de un cambio de contenido. Los cursores posteriores al último evento de la tarea o el hilo devuelven `invalid_cursor`.

**Mediciones locales en macOS arm64, compilación de depuración.** Con dos clientes y tres bifurcaciones de 30.000 eventos, la mediana de la consulta de B pasó de 222 a 154 ms al validar por filas y copiar en bloque dentro de SQLite. La escritura aún ocupa el catálogo compartido. Con 30 paquetes pequeños cifrados, verificar todo el grupo tardó 2,80 ms y detectar la copia reciente tardó 0,14 ms. Son observaciones locales. El coste de crear y rotar una copia sigue incluyendo el examen del grupo completo.

**Validación local.** Pasaron 344 pruebas, incluidas 107 de contrato. El host conservó la espera automática sin clientes, rechazó el acceso en frío durante la espera y permitió crear la copia tras cancelar y cerrar. Dos procesos de copia con Git sobre el mismo catálogo dejaron dos paquetes verificados y ningún trabajo temporal. Los cuatro pilotos pasaron con proveedores simulados. Las cinco rondas de D-024 con 20.000 hechos terminaron con cinco aplicaciones, cuatro rechazos y una cancelación.

#### D-024.24 · Aceptación final del candidato corregido

- [x] Registrar el SHA exacto y los resultados de formato, compilación bloqueada, Clippy sin avisos, pruebas incluidas las ignoradas, Gitleaks y los cuatro pilotos. Ejecutar `LEGION_ROUNDS=50 bash piloto/d024/accept.sh` en macOS arm64 con proveedores simulados y perfiles desechables.
- [x] Recorrer dos proyectos con el cliente del protocolo, desde la apertura hasta la reconexión, revisión y cierre. Verificar las regresiones de D-024.15 a D-024.23 y documentar los límites restantes antes de proponer `0.1.0-alpha.1`. La aceptación es local. GitHub Actions y otra auditoría general quedan como opciones.

**[Resultado de la aceptación](piloto/d024/RESULTADOS.md#d-02424).** Candidato `9b3bf344f850458dd24f4c38b61119d23c3b894a` aprobado para integrar M3 en macOS arm64. Pasaron 344 pruebas, 107 de contrato, y los cuatro pilotos. En 50 rondas se aplicaron 50 propuestas una sola vez, se rechazaron 49 y se canceló una. El cliente Swift recuperó el cursor sin heredar permisos. Se propone evaluar la publicación de `0.1.0-alpha.1` por separado.

**Después de la primera alpha.** Planificar [Legion Adaptive Routing](#legion-adaptive-routing) en dos entregas, recomendaciones locales y selección automática opcional. No condiciona la primera alpha ni el inicio de M3. Computer Use real en macOS, clientes completos para Windows y Linux y validaciones cruzadas de recuperación. Ollama opcional, visor de grafos y destinos remotos de copia quedan para ampliaciones posteriores. Evaluar un modelo local especializado en recuperación solo si las mediciones lo justifican.

Los [procedimientos reutilizables](#procedimientos) amplían la memoria local tras la alpha y se pueden probar con agentes simulados antes de activar la selección automática de modelos.

<a id="modo-auditoria"></a>
### Modo de auditoría independiente · previsto en M4.6

`/review` revisa una tarea dentro del ciclo de desarrollo. `/audit` evaluaría una revisión concreta del proyecto antes de decidir si está lista para publicar. Esta propuesta queda fuera del cierre de D-024 y no condiciona M3.

1. **Elegir el alcance.** Ofrecer cambios de la rama, un commit o el proyecto completo. Mostrar la revisión exacta, el alcance que saldría del equipo, los proveedores elegidos y los límites de tiempo y cuota. Un solo auditor es suficiente. Permitir varios en paralelo y modelos locales. Si un modelo gratuito alcanza el límite, pausar antes de pasar a uno de pago sin autorización.
2. **Preservar la independencia.** Preparar una copia temporal por auditor con el contenido autorizado. Excluir credenciales, perfiles, archivos privados, memoria del grafo e informes anteriores por defecto. Los auditores trabajan por separado, sin permisos de escritura sobre el proyecto original, aprobación, publicación ni acceso a las conclusiones de otros revisores.
3. **Comprobar la evidencia.** Ejecutar los verificadores autorizados en copias desechables mediante Project Discovery. Identificar cada hallazgo por revisión, archivo, ubicación, impacto y evidencia. Distinguir resultados reproducidos, observaciones de código, hipótesis y pruebas no realizadas. Conservar los desacuerdos al agrupar duplicados.
4. **Entregar un informe privado.** Guardar el resultado fuera del repositorio. Mostrar bloqueos y un veredicto propuesto. Solo a petición del usuario, comparar con auditorías anteriores o convertir hallazgos seleccionados en objetivos `/goal`. Cada corrección conserva el flujo normal de revisión y aprobación.

**Aceptación propuesta.** Con dos auditores simulados, un defecto conocido y un falso positivo, comprobar que el segundo auditor no recibe el informe del primero, que el árbol original queda intacto, que se respeta el presupuesto y que se mantiene la distinción entre evidencia y consenso. Repetir con un solo proveedor y sin conexión externa.

### Hitos de producto

Los hitos agrupan criterios de entrega y pueden avanzar en paralelo. M0 sigue abierto hasta comprobar la ventana compartida en las tres plataformas.

| Hito | Entrega | Criterio de aceptación |
|---|---|---|
| **M0 · Base** | Workspace Rust, contratos de modelos, agentes y comandos, diagnóstico de capacidades y compilación por plataforma. | El cliente compartido abre una ventana de prueba en cada sistema, conecta con Legion y muestra sus capacidades sin invocar un modelo. |
| **M1 · Motor** | SQLite, Git, grafo local, constructor de contexto y adaptadores simulados de agentes y escritorio. | D-001 pasa en una copia de ensayo. D-004 recupera fuentes entre hilos sin cruzar proyectos. Duplicar, cancelar o reiniciar no lanza dos veces el mismo encargo. Denegar Computer Use produce cero acciones. Probar objetivos persistentes y aislamiento entre proyectos con agentes simulados. |
| **M1.1 · Portabilidad y recuperación** | UUID por proyecto, exportación selectiva, copias cifradas y restauración en una instalación limpia. | D-015 recupera memoria y código opcional en otra ruta, sin mezclar proyectos, repetir tareas ni reutilizar permisos. |
| **M1.2 · Medición y presupuestos** | D-022, perfiles e instancias simultáneas, consumo por cuenta y reservas. | Dos sesiones comparten un límite sin duplicarlo y un perfil independiente mantiene su propio saldo. |
| **M2 · Delegación** | Integraciones de OpenCode, Codex, Claude Code y Antigravity por etapas. Probar primero OpenCode con Claude Code y un adaptador directo intercambiable. | El resultado vuelve al hilo original, con las pruebas y el parche pendientes de revisión. D-005 comprueba el relevo sin OpenCode y sin repetir acciones. D-006 verifica ambos modos, el relevo bidireccional y los equipos parciales. |
| **M3 · Interfaz común en macOS** | Diseño con datos simulados y conexión gradual según los [criterios de integración](#revision-cruzada). Chat, adaptación visual de macOS, pestañas de proyecto, editor contextual, comandos y /goal, selector de equipo, memoria, terminal y Git. | D-001, D-007, D-008 y D-009 validan apertura externa, editor temporal, Git, dos proyectos y objetivos independientes. El chat conserva el borrador. Tras cerrar, recuperar el hilo y sus fuentes con otro coordinador. |
| **M4 · Computer Use** | Primer adaptador real en Mac. Prueba de interfaz D-002 y ajuste reversible D-003. | Se limita la ventana, funciona Detener y se conservan evidencias seguras. Denegar permisos deja operativo el chat. |
| **M4.6 · Uso diario** | [Cuatro modos de trabajo](#m46), [seis entregas de estabilización](#m46-estabilidad) y [siete entregas de integración](#m46-harness). | Completar un cambio real con pruebas, auditoría, commit local y reapertura sin depender de otro cliente. |
| **M5 · Windows y Linux** | Validar el mismo cliente con los adaptadores de Windows y Linux, permisos y paquetes propios. | Repetir la batería en cada sistema. Publicar qué sesiones gráficas admiten observación, acciones y pruebas. Si falta una capacidad se desactiva de forma explícita. |
| **M6 · Ampliación** | Ollama opcional, visor de grafos, búsqueda semántica optativa y funciones avanzadas de Git. | Probar cada adaptador sin los otros, comprobar fallos de autenticación y validar que nunca se publica un commit sin la acción del usuario. |

**Primera demostración.** Enviar desde el chat «Corrige el formato del reloj y pruébalo». El repositorio de ensayo contiene un fallo reproducible para 65 segundos. Legion muestra el paso de una a dos pruebas correctas. El usuario aplica el parche, prepara el archivo y crea un commit local. La prueba visual posterior utiliza otra aplicación de ensayo, descrita en [D-002](COMPUTER_USE.md).

**Pruebas de independencia.** Los recorridos [D-004, D-005 y D-006](piloto/README.md) forman parte de la aceptación del motor. El cambio de proveedor se valida primero con adaptadores simulados y después con dos integraciones reales autorizadas.

## 9. Punto de partida y decisiones pendientes

En el Mac de referencia se localizaron Git, Node, Codex CLI y la CLI de OpenCode 2.5.1 dentro de la aplicación. El detector debe permitir seleccionar una ruta manual si el ejecutable no figura en el PATH. En M0 se instaló Rust con Homebrew. El detector local encuentra también Claude Code en la extensión de VS Code.

Quedan por decidir las versiones mínimas del sistema, el formato de distribución de Linux y los componentes de la terminal compartida. Se validarán con una prueba de instalación, accesibilidad, escalado, caracteres Unicode, interrupción y recuperación de sesión. La CLI conserva evidencias y permite consultar la memoria entre objetivos. Quedan por validar la continuidad entre hilos locales, los relevos por capacidad, la interfaz compartida y el control del escritorio.
