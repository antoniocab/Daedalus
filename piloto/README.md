# D-001 · Primera delegación de Legion

**Fallo intencionado.** Estas dos pruebas sirven para comprobar que Legion es capaz de distinguir una propuesta correcta de una que rompe el proyecto. El ejemplo funciona con Node sin instalar paquetes.

## Ejecutar el control automático

Desde la raíz de Daedalus, ejecuta `cargo run --locked --bin legion -- pilot --key estreno`. La primera versión de Legion prueba una copia temporal del ejemplo, guarda las evidencias con el diff y deja la propuesta en revisión. Usa otra clave para repetir el ensayo. Los pasos de worktrees, aplicación y delegación real de este documento son criterios de aceptación futuros.

## Reproducir el fallo

Desde esta carpeta, ejecutar `node --test test/duracion.test.mjs`. Debe pasar una prueba y fallar la de los segundos de una cifra. El resultado actual para 65 segundos es `01:5`.

## Encargo para el coordinador elegido

> Delega en un participante habilitado la corrección del formato de la duración. Para 65 segundos espero 01:05. Solo se puede cambiar src/duracion.mjs. No cambies las pruebas ni añadas dependencias. Devuélveme el diff y el resultado de ambas pruebas para que decida si lo aplico.

## Protocolo del futuro piloto

1. Crear una copia temporal de esta carpeta y convertir exclusivamente esa copia en un repositorio Git local con una revisión inicial. No ejecutar el piloto dentro del código de Daedalus.
2. Conservar la revisión base y el estado inicial. Verificar el fallo y preparar un worktree de tarea.
3. Aplicar primero la corrección de control con un ejecutor simulado. En M2 repetir desde la misma base limpia con los adaptadores reales disponibles, empezando por OpenCode y Claude Code.
4. Validar el alcance, ejecutar las dos pruebas en el worktree y revisar el parche. La carpeta principal debe permanecer limpia hasta la aprobación.
5. Ensayar por separado las decisiones de la tabla. Para cada ensayo partir de la base original.

| Caso | Resultado exigido |
|---|---|
| Aplicar | Pasan 2 de 2. Solo cambia el archivo permitido y no se crea un commit. |
| Descartar | La copia principal sigue limpia. Se conserva el registro de la decisión. |
| Repetir la solicitud con la misma clave | Hay una sola tarea y un solo lanzamiento. |
| Alterar una prueba o añadir otro archivo | Bloqueo antes de ejecutar las pruebas de la propuesta. |
| Cambiar la rama base a mitad del proceso | Se invalida la aprobación y se conserva la propuesta aislada. |
| Cerrar durante la ejecución | Se recupera el estado sin lanzar otro agente automáticamente. |
| Sin acceso al proveedor | Se explica el bloqueo. No se activan pagos ni se envía la tarea a otro servicio. |

## Resultado de control

Con Node 26.13.0 se reprodujo el fallo previsto. En una copia de control se aplicó `.padStart(2, '0')` al texto de los segundos y pasaron las dos pruebas. El original conserva el defecto. La prueba de control solo valida el ejemplo. La integración con Legion se comprobará en M1 y M2.

## Comprobación desde los clientes nativos

Repetir este recorrido en macOS, Windows y Linux. Registrar sistema, versión, revisión de Legion, resultado y evidencia por paso.

1. Abrir el proyecto y preguntar por el formato. Debe ser posible conversar sin delegar ni solicitar Computer Use.
2. Escribir un borrador, seleccionar el archivo en **Archivos**, adjuntarlo, abrirlo externamente y revelarlo en el gestor del sistema. Repetir desde el enlace del chat. Un clic en el árbol abre el editor temporal y el menú contextual permite la apertura externa. Los enlaces del chat requieren elegir Editar de forma explícita. Se conservan el borrador y los adjuntos.
3. Enviar el encargo y comprobar que el hilo muestra los pasos del coordinador, el ejecutor y Legion. Abrir la terminal, comprobar la ruta y cerrarla sin interrumpir el trabajo.
4. Pulsar **Revisar cambios**. El diff aparece únicamente en la pestaña **Git** con el archivo seleccionado. Al volver a **Archivos** se oculta. La conversación permanece en el centro. Revisar la propuesta antes de aplicarla. El índice y el árbol principal siguen limpios. Tras aplicar, el archivo debe aparecer en **Cambios**.
5. Preparar el archivo, añadir una modificación local adicional y comprobar las dos diferencias. El commit debe incluir solo la versión preparada. La modificación posterior queda local, sin publicar.
6. Cerrar y volver a abrir. Deben recuperarse el hilo, el resultado y la rama, sin repetir el encargo.

El caso D-001 solo requiere pruebas por comandos. [D-002 y D-003](../COMPUTER_USE.md) especifican la aplicación de ensayo de ventana y el cambio de configuración. [Volver al plan](../PLAN.md).

## D-004 · Memoria entre hilos

1. Registrar el error de D-001, el parche P1 y sus dos pruebas en el proyecto Reloj. Abrir otro proyecto con un archivo del mismo nombre y un resultado distinto.
2. Abrir un hilo nuevo en Reloj. Preguntar por qué se cambió el formato y cómo se verificó. Deben aparecer el error, la ruta, la revisión y las fuentes de las dos pruebas, sin datos del segundo proyecto.
3. Cambiar el archivo a P2. El resultado de P1 debe quedar como antecedente. No afirmar que P2 está probado.
4. Exportar e importar el grafo, comprobar las relaciones y eliminar un recuerdo. Comprobar que se retiran sus vínculos y entradas de búsqueda. Un ciclo de relaciones no debe provocar consultas interminables.

## D-005 · La prueba de la cabra 🐐

**Prueba reproducible D-019.4** · Desde la raíz, con Node y Git instalados, ejecuta los siguientes comandos.

```sh
cargo build --workspace --locked
./target/debug/legion relay-demo
cargo test --locked -p legion-host --test contracts relay::
cargo test --locked -p legion-host --test contracts project_relay -- --ignored
```

La demo usa datos sintéticos, una base temporal y seis entregas. Solo autoriza el resumen preparado para cada paso y, en la coordinación, una evidencia concreta. El informe debe terminar en `review` con `replayed: false`. La huella corresponde al informe original con su diff. El registro conserva origen, destino, paso, clave, política y autorrevisión. Una entrega sin confirmación bloquea las siguientes. El piloto limita cada paso a una vez por propuesta.

Los contratos prueban la pérdida de respuesta, la competencia entre vistas previas y el cambio de equipo. Una prueba independiente cambia de OpenCode a Claude y Codex por el socket del host usando tres ejecutables simulados. La demo no habilita herramientas para Cabra en el catálogo normal ni transfiere permisos de escritorio.

Con el parche de D-001 pendiente de revisión, desconectar al proveedor inicial y cargar un adaptador de prueba sin red. El perfil Cabra de solo texto puede explicar el problema. El perfil Cabra con herramientas puede coordinar y consultar evidencias. No recibe sesiones privadas, credenciales ni permisos antiguos. Debe haber un solo parche y el mismo número de ejecuciones de D-001 tras el relevo.

Repetir con dos conexiones reales autorizadas antes de declarar interoperabilidad. Si la ejecución anterior quedó en estado incierto, el resultado correcto es la pausa para reconciliar el estado.

## D-006 · Participación y relevo bidireccional

| Equipo y modo | Comprobación |
|---|---|
| OpenCode y Claude Code · Solo coordinar | Si coordina OpenCode, únicamente Claude Code puede ejecutar. Deshabilitar Codex y Antigravity no bloquea la tarea. |
| OpenCode y Claude Code · Coordinar y participar | OpenCode puede crear una prueba, Claude Code implementar y OpenCode comprobarla. Invertir los papeles cuando las capacidades lo permitan. |
| Cabra, Codex, Claude Code y Antigravity | La cabra reparte trabajo entre los tres. Codex entrega a Claude Code y este a Antigravity. Al habilitar participación, la cabra también puede recibir una subtarea. |
| Solo la cabra | En modo exclusivo se conserva el plan pendiente. Con participación activa puede ejecutar una subtarea aislada. El resultado queda identificado como autorrevisión. |
| Excepción por tarea | Guardar «Solo coordinar» en el proyecto y habilitar participación para un encargo. El siguiente encargo vuelve al modo exclusivo. |
| Ciclo o alias | Rechazar un segundo lanzamiento con la misma clave, un relevo sin avance o un intento de usar un alias del coordinador excluido. |
| Cambio de coordinador | Conservar tareas y memoria, volver a resolver los participantes autorizados y no heredar una sesión de Computer Use. |

Estos son criterios de aceptación para el motor. La maqueta permite explorar el reparto con datos simulados. El [ciclo real de revisión](CICLO.md) se validó para OpenCode → Codex → Claude Code. El [cambio de coordinador antes de revisar](CICLO.md#d-0197) se validó con tres proveedores reales y un reinicio del host.

## D-007 · Edición solo al abrir un archivo

1. Dejar un borrador de chat con adjunto. Comprobar que un mensaje, un enlace, un diff y una respuesta del agente no abren el editor.
2. Elegir un texto en Archivos. Editar y cerrar. Cancelar conserva el documento. Descartar deja el original. Guardar modifica solo la copia de trabajo y se vuelve al hilo con el borrador intacto.
3. Preparar un cambio en Git, volver a editar y guardar. El índice debe conservar la versión preparada. Revisar ambas versiones exclusivamente en Git.
4. En la aplicación nativa, modificar externamente el archivo mientras se edita. El guardado debe bloquearse hasta resolver el conflicto. Probar también un binario, una ruta fuera del proyecto y un archivo sin permisos.

## D-008 · Pestañas de proyectos

Abrir dos carpetas distintas con un README del mismo nombre. En A dejar una edición sin guardar y una tarea en curso. En B abrir una terminal, escribir otro borrador y consultar Git. Volver a A y verificar texto, selección, rama, objetivo, terminal y resultados independientes. No deben cruzarse recuerdos, permisos, mensajes ni tareas. Reabrir una raíz existente enfoca su pestaña. Cerrar A pide resolver su edición sin interrumpir B.

## D-009 · Menú de comandos y /goal

1. Escribir `/`, filtrar con `go`, recorrer con las flechas y completar con Tab. Escape cierra el menú. Un texto pegado o una respuesta del modelo no debe ejecutar acciones.
2. Crear un objetivo en A y otro en B. Pausar A, volver a B y comprobar que conserva su estado. Reanudar A y cambiar su coordinador sin repetir trabajo ya verificado.
3. Agotar un presupuesto, provocar falta de progreso y simular una interrupción. Cada caso debe detener la continuidad y conservar el punto de control. No aceptar una prueba de una revisión anterior como evidencia vigente.
4. Confirmar que `/diff` abre Git, `/commit` espera una decisión humana y `/goal clear` conserva historial, archivos y cambios. La maqueta valida la interacción. Los ciclos autónomos y la persistencia se prueban en el motor.
