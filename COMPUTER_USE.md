# Legion · Computer Use

[Volver al plan](PLAN.md) · [Simular una sesión en la maqueta](Mapa.html)

**Objetivo** · Probar aplicaciones reales y cambiar preferencias concretas desde la conversación. La capacidad pertenece a Legion y se comparte entre los clientes nativos. D-021.5 implementa el simulador. M4.1 observa la ventana de ensayo en macOS. M4.3 permite interactuar con las dos compilaciones de Reloj. Para ensayar el flujo en la maqueta, abre **Prueba en ventana** en la lista de conversaciones.

## M4.1 · Ensayo desde el chat de macOS

Escribe `/computer` sin argumentos. Daedalus comprueba el proyecto y el hilo seleccionados y aplica el perfil descrito abajo. Con el perfil inicial muestra una confirmación nativa. Denegar deja el chat disponible. Si aceptas, el controlador pide a Legion `observe_clock` para ese proyecto. El host consume el permiso al tramitar la operación y devuelve el identificador aleatorio de la solicitud. El permiso de simulación no sirve para esta operación.

El cliente inicia el auxiliar incluido en la app. Reloj comunica su número de ventana por una tubería privada. Daedalus consulta solo ese número y comprueba el proceso propietario, la capa y la presencia en pantalla. El auxiliar se cierra al terminar y tiene un temporizador propio de cuatro segundos. El resultado solo acredita la presencia de la ventana. No comprueba que esté libre de oclusiones ni que la conversión funcione. Desde M4.3 el resultado empieza vacío y se calcula al pulsar Convertir.

El diálogo pertenece al cliente nativo de confianza. El host valida controlador, proyecto y permiso, sin verificar físicamente el gesto del usuario. El chat recibe un estado efímero. No se piden permisos de accesibilidad o grabación, ni se guardan imágenes o se comparte el resultado con modelos.

## M4.4 · Ajustes reversibles de Reloj en macOS

En un hilo activo, selecciona **Pedir aprobación** o **Automático**. Ambos requieren confirmación nativa para cambiar el formato. **Desactivado** impide iniciar el ensayo. Se usa una preferencia privada de Reloj por proyecto, fuera del repositorio. La hora de macOS permanece intacta. Estos comandos no consultan modelos.

| Comando | Resultado |
|---|---|
| `/clock-format` | Si el formato es de 12 h, activar 24 h, reabrir el auxiliar, comprobar el valor, restaurar 12 h y verificarlo en un tercer proceso. Si ya era de 24 h, conservarlo. |
| `/clock-format restore` | Revisar y autorizar una restauración pendiente tras una interrupción. |
| `/clock-format 24` o `/clock-format 12` | Guardar el formato elegido en el perfil de ensayo y verificarlo tras reabrir. Requiere un permiso específico para el cambio permanente. |

El perfil empieza en 12 h. Se muestra una hora de ejemplo de 13:05 para distinguir los formatos. La casilla **Usar formato de 24 horas** permite intervenir manualmente. El cliente compara el formato y la revisión antes de cada escritura. El valor anterior, la revisión nueva y el formato actual se guardan juntos en `clock-format.json` mediante sustitución atómica bajo bloqueo del directorio. Un cambio desde la casilla crea otra revisión y cancela la restauración automática, aunque se vuelva al mismo valor.

**Detener** o perder el foco interrumpe el flujo. Si el cambio temporal ya se guardó, el chat muestra la restauración pendiente, también al reabrir el proyecto. El programa espera una nueva autorización para restaurar. Reabrir un chat nunca ejecuta acciones de escritorio por sí solo. Los cambios permanentes no se revierten automáticamente.

## M4.3 · Probar la conversión en macOS

Escribe `/clock` en un chat activo. Daedalus pide confirmación nativa para probar las dos versiones en primer plano, incluso si autorizaste la observación automática. Desactivado bloquea el ensayo. La autorización `test_clock` de Legion se consume una vez por pareja de pruebas. Los permisos de simulación y observación no sirven para escribir.

1. El cliente abre `ClockOriginal`, comprueba el identificador de ventana y el proceso propietario y solicita tres operaciones en orden. Introducir 65 en Segundos, pulsar Convertir y leer Resultado.
2. Solo si la etiqueta devuelve `01:5` abre `Clock` y repite la prueba. Para darla por válida exige `01:05` en la segunda versión. El chat muestra los valores observados y el esperado.
3. Usa **Pausar**, **Reanudar** o **Detener** en la ventana de Reloj. Cambiar de ventana interrumpe el ensayo. Cada versión tiene 15 segundos para los pasos, incluida la pausa. El auxiliar se cierra por sí solo a los 18 segundos.

**Alcance.** Son dos ejecutables AppKit compilados con la aplicación. La prueba usa un canal local y un adaptador cooperativo dentro de Reloj que actúa sobre los controles mediante NSAccessibility. El cliente solo puede pedir el paso siguiente. No hay automatización de aplicaciones ajenas, coordenadas globales, capturas, envío a modelos ni petición de privilegios del sistema. El resultado es local y efímero. Generar y compilar un parche en un ciclo de agentes sigue fuera de este ensayo.

La batería de macOS incluye `test-clock.sh` para comprobar los límites con controles reales y `test-goals.sh` para recorrer el flujo desde el chat con decisiones simuladas.

## M4.2 · Permisos por proyecto y solicitudes del modelo

En el chat de macOS, abre el escudo o candado junto al selector de modelo. La elección se guarda localmente por identificador de proyecto.

| Perfil | Comportamiento |
|---|---|
| Desactivado | Bloquea el ensayo y el envío de solicitudes de Computer Use desde el compositor. |
| Pedir aprobación | Valor inicial. Confirma cada apertura en macOS. Una denegación consume la solicitud. |
| Automático | Confirma una vez al activarlo. Se permite abrir y comprobar el Reloj incluido, también tras reiniciar. Vuelve a otro perfil para revocar esta preferencia. |

- `/computer` ejecuta la comprobación local sin consultar a un proveedor.
- `/computer comprobar Reloj` envía un turno al modelo directo seleccionado, sin contexto adicional. Puede consumir cuota aunque deniegues la apertura. El agente puede declinar o pedir la prueba con la respuesta exacta `LEGION_OBSERVE_CLOCK`. Los mensajes normales y el historial no activan esta ruta. El resultado se muestra en el chat y no se devuelve automáticamente al modelo.
- El cliente nativo de confianza aplica el perfil. El agente no puede escogerlo mediante la respuesta ni proporcionar rutas, comandos o parámetros. El host consume un permiso y valida la solicitud contra el turno externo iniciado por ese controlador. Exige el mismo proyecto, hilo, clave de turno, una respuesta completa y un máximo de 60 segundos desde la aceptación del turno. Solo queda pendiente la última solicitud por conexión. Un cambio de proyecto o hilo activo invalida la solicitud en el cliente.
- El perfil afecta exclusivamente a la observación de Reloj. No concede permisos de archivos, Git, terminal, capturas, entrada o envío externo. Las operaciones de los proveedores fuera de este flujo mantienen sus propias políticas. Las futuras acciones de escritura necesitarán una autorización nueva. El diseño de sesiones de varios pasos y herramientas para equipos que sigue en este documento queda pendiente.

<a id="d-0215"></a>
## D-021.5 · Pruebas locales del motor

El host asigna un permiso de un uso a una raíz de proyecto. El cliente recibe un destino relativo autorizado o un informe de simulación. La CLI de macOS distingue tres operaciones.

| Permiso del host | Comando tras `legion --host-profile "$PERFIL" --project "$PROYECTO" desktop` | Efecto |
|---|---|---|
| `--issue-open` | `open --dry-run README.md` | Comprueba un documento regular sin bits de ejecución. Al omitir `--dry-run`, pide a macOS que lo abra con la aplicación predeterminada. |
| `--issue-reveal` | `reveal --dry-run README.md` | Valida un archivo o carpeta. Al omitir `--dry-run`, pide a Finder que lo seleccione. |
| `--issue-simulation` | `simulate clock --allow` | Ejecuta Reloj en memoria. Sin `--allow` la CLI deniega la solicitud. |

El host rechaza rutas absolutas, componentes `..`, `.git`, enlaces simbólicos y archivos con varios enlaces físicos. Antes de despachar, el cliente comprueba proyecto, ruta, permiso, dispositivo e inodo. Solo abre documentos de confianza. La aplicación asociada puede ejecutar acciones propias. La validación y la apertura por nombre son operaciones separadas. Quedan pendientes el selector de aplicación cuando falla la asociación y la validación visual de Finder.

### Ejemplo en zsh

Compila con `cargo build --workspace --locked`. En dos terminales, desde Daedalus, define la misma raíz absoluta en `PROYECTO` y una ruta privada nueva fuera de ella en `PERFIL`. En la primera terminal inicia el host.

```sh
target/debug/legion-host --profile "$PERFIL" --issue-simulation "$PROYECTO"
```

En la segunda terminal pega el permiso privado al solicitarlo. Cada nueva invocación necesita otro permiso.

```sh
read -rs 'permiso?Permiso de simulación '
printf '%s\n' "$permiso" | target/debug/legion --host-profile "$PERFIL" \
  --project "$PROYECTO" desktop simulate broken-clock --allow
unset permiso
```

El informe incluye la sesión, el escenario, los pasos en orden, el resultado y si queda una restauración pendiente. `broken-clock` detecta `01:5` en lugar de `01:05`. `clock` pasa. `temporary24h` cambia una preferencia simulada, reabre el reloj, comprueba el valor y lo restaura. `lost-focus` y `credentials` interrumpen la prueba antes de escribir. `unreadable` termina sin una conclusión verificable.

### Controles y límites

El protocolo ofrece `request` y `control` con `allow`, `deny`, `next`, `pause`, `resume` y `stop`. Cada `next` ejecuta como máximo un paso. La CLI recorre automáticamente el escenario permitido. Los controles interactivos quedan para el cliente gráfico. Se permite un recorrido por conexión, sin reintentos. `--limit` admite de 1 a 20 pasos y `--seconds` de 1 a 120 segundos desde la solicitud. El presupuesto se comprueba antes de avanzar. Al desconectar se descarta la simulación.

El motor no invoca proveedores, no captura pantallas y no toca preferencias reales. La aplicación de macOS ofrece los ensayos reales D-002 y D-003 mediante los comandos descritos arriba.

```sh
cargo test --locked -p legion-computer-use
cargo test --locked -p legion-host --test contracts -- desktop:: --ignored --test-threads=1
```

## 1. Cuándo se activa

| Petición | Camino previsto |
|---|---|
| «¿Por qué ocurre este error?» | Conversación. Consultar el contexto que el usuario haya autorizado. |
| «Corrígelo y ejecuta la suite» | Trabajo aislado y pruebas por comandos ya autorizados. No solicitar captura de pantalla. |
| «Abre Reloj, introduce 65 y comprueba qué aparece» | Ofrecer una sesión de prueba sobre Reloj y verificar el resultado visible. |
| «Activa el formato de 24 horas en Reloj» | Presentar el valor anterior y el nuevo. Solicitar permiso para ese ajuste y comprobarlo tras aplicarlo. |

El modelo propone el siguiente paso. Legion observa el estado, valida el permiso antes de cada acción, ejecuta la operación y registra el resultado. Una aplicación compatible puede manejarse mediante su árbol de accesibilidad. La interpretación visual adicional necesita un modelo con visión. El usuario decide si las imágenes pueden salir del equipo.

## 2. Qué ve el usuario

![Ejemplo de una sesión de prueba finalizada en el chat de Daedalus](Prueba-ventana.png)

1. **Solicitud en el chat.** La tarjeta identifica la tarea, la aplicación, la ventana o el proceso previsto, el proveedor y los datos que puede recibir. Ofrece **Permitir esta vez** y **Denegar**. En una prueba de ajustes se añade el cambio propuesto y si se conservará.
2. **Ejecución.** Se muestra la última acción, el número de intentos y los controles **Pausar** y **Detener**. El detalle se puede desplegar para consultar pasos y evidencias. Al cambiar de hilo queda un indicador de sesión activa con acceso a Detener.
3. **Resultado.** El mensaje indica qué se hizo, el valor esperado, el observado y el estado de la comprobación. Distinguir «Correcta», «Fallida», «Sin verificar», «Denegada» y «Detenida». El código modificado se revisa con el flujo de Git habitual.

### Alcance de los modos

- **Observación.** Leer controles autorizados sin interactuar. Capturar únicamente si se concedió ese permiso.
- **Supervisado.** Pedir confirmación en los pasos que alteran el estado. Es la propuesta inicial para ajustes.
- **Prueba autónoma.** Ejecutar la secuencia completa autorizada en una aplicación de ensayo, dentro de un límite de tiempo, acciones e intentos. El usuario puede intervenir en cualquier momento.

Para la primera prueba se proponen 2 minutos, 20 acciones y un máximo de 2 intentos en total. Son valores de partida configurables. Agotar el límite devuelve el control al usuario. El envío de imágenes a otro proveedor y los cambios de configuración persistentes requieren una autorización independiente.

## 3. Contrato del motor

El módulo `legion-computer-use` publica capacidades al iniciar cada sesión. El puente MCP ofrece únicamente las operaciones concedidas. La aprobación pertenece a la interfaz del usuario.

| Operación propuesta | Comprobación de Legion |
|---|---|
| `desktop_request` | Validar tarea, aplicación, propósito, presupuesto y destinatario. Crear una solicitud pendiente. |
| `app_launch` | Resolver el ejecutable aprobado y vincular el proceso y la ventana resultantes a la sesión. No aceptar una orden de shell. |
| `ui_inspect` | Devolver referencias efímeras a los controles de la ventana permitida, ocultando campos protegidos. |
| `window_capture` | Confirmar destino y permiso de captura. Filtrar datos sensibles antes de compartir. Si el área no se puede aislar, omitir la captura. |
| `ui_action` | Permitir solo las acciones concedidas, como pulsar, escribir en un campo, desplazar, arrastrar o redimensionar. Comprobar la identidad del objetivo justo antes de actuar. |
| `ui_assert` | Comparar el resultado con una condición concreta usando texto accesible, estado verificable o evidencia visual. Si no se puede decidir, marcar «Sin verificar». |
| `desktop_end` | Invalidar referencias, liberar recursos y devolver el informe. El usuario puede interrumpir por un canal independiente del modelo. |

**Estados** · Inactiva → Esperando permiso → Activa → Verificando → Finalizada. Pausar detiene nuevas entradas hasta revalidar el destino. Denegar, detener, caducar o perder el proceso invalida la autorización. Una sesión interrumpida no se reactiva al abrir la aplicación.

**Evidencias** · Guardar identificador de tarea, orden de acciones, aplicación, versión probada, tiempos, valor esperado, valor obtenido y motivo de parada. Conservar capturas solo si se autorizan. Presentar localmente los resultados antes de enviar evidencia a otro agente. Los cambios de código siempre se relacionan con la revisión y el parche que se probaron.

**Cambio de agente o modelo.** El relevo invalida el permiso de escritorio activo. Se conservan las comprobaciones verificadas y la referencia al resultado permitido. Los datos visuales y las referencias de controles no pasan de un proveedor a otro automáticamente. Una nueva sesión requiere autorización. El grafo registra la relación entre prueba, revisión y resultado, sin guardar imágenes ni pulsaciones por defecto. Un recuerdo de una aprobación anterior nunca funciona como permiso nuevo.

## 4. Adaptadores del sistema

| Sistema | Observación e interacción | Validación en equipo real |
|---|---|---|
| macOS | [Accessibility](https://developer.apple.com/documentation/applicationservices/1462091-axuielementperformaction) para controles y acciones. [ScreenCaptureKit](https://developer.apple.com/documentation/ScreenCaptureKit) para la ventana seleccionada. XCTest y [XCUIAutomation](https://developer.apple.com/documentation/xcuiautomation/xcuiscreenshot) para regresiones repetibles. | Probar permisos de accesibilidad y grabación de pantalla por separado. Comprobar si una acción necesita primer plano. |
| Windows | [UI Automation](https://learn.microsoft.com/en-us/windows/desktop/winauto/entry-uiauto-win32) y [Windows Graphics Capture](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture). | Verificar foco, cambio de escala y múltiples monitores. Parar ante elevación de privilegios o escritorio protegido. |
| Linux | [AT-SPI](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/) y [portales del escritorio](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) cuando estén disponibles. | Registrar el entorno y probar Wayland y X11 por separado. Ofrecer observación o pruebas por comandos si falta el control solicitado. |

**Límite importante.** El sistema operativo puede conceder permisos más amplios que una sola ventana. Legion debe imponer el límite de aplicación y tarea. Si la única opción exige entrada global y no puede comprobar el foco, se detiene. No prometer ejecución en segundo plano ni control simultáneo del mismo escritorio por varios agentes.

## 5. Prevención de efectos no deseados

- Una sesión de entrada activa por escritorio. Aplicaciones y ventanas auxiliares nuevas necesitan validación. Bloquear la propia ventana de autorización de Daedalus, la terminal del usuario y los diálogos de seguridad.
- El contenido en pantalla es información de la aplicación. Nunca amplía las instrucciones, permisos o destinos aprobados.
- No introducir credenciales ni leer campos protegidos. Si se requiere iniciar sesión, devolver el control al usuario. No registrar pulsaciones sensibles ni usar el portapapeles personal como canal de transporte.
- Una prueba puede usar un perfil desechable y datos de ensayo. El worktree de Git no aísla los efectos que una aplicación en ejecución tenga sobre el sistema.
- Para un ajuste temporal, registrar el valor anterior y restaurarlo al finalizar si el permiso lo incluye y el valor sigue siendo el que escribió Legion. Si el usuario lo cambió, no sobrescribirlo. Tras una parada de emergencia, no emitir acciones adicionales y avisar de cualquier restauración pendiente.
- **Detener** tiene prioridad sobre reintentos, herramientas y mensajes del modelo. Invalidar la sesión, retirar las acciones en cola y comprobar que no se emitieron nuevas entradas. El cierre de la aplicación cancela los permisos activos.

## 6. Pruebas que autorizan la entrega

### D-002 · Una ventana real de ensayo

Preparar una pequeña aplicación de prueba independiente de la función Node de D-001. Debe incluir un campo «Segundos», el botón «Convertir» y una etiqueta de resultado. Proporcionar una compilación con el defecto y otra corregida. M4.3 cubre el recorrido con dos compilaciones conocidas. El paso 3 describe la futura conexión al ciclo de parches.

1. Abrir la compilación defectuosa con un perfil temporal. Autorizar únicamente la ventana de Reloj.
2. Introducir 65, pulsar «Convertir» y comparar el texto con `01:05`. Debe detectarse `01:5` y registrarse el fallo.
3. El ejecutor propone la corrección. Legion verifica el alcance, compila la nueva revisión y vuelve a abrir la aplicación aprobada. Si su identidad cambia fuera de lo aprobado, solicitar permiso otra vez.
4. Repetir la acción, exigir `01:05` y devolver el resultado al chat con ambas evidencias. El usuario conserva la decisión sobre el parche.

### D-003 · Una preferencia reversible

En el perfil de ensayo, leer el formato de hora, solicitar permiso para cambiarlo a 24 horas, aplicarlo y releerlo. Comprobar que persiste al reabrir. Restaurar el valor previo si se autorizó una prueba temporal. Para un cambio solicitado como permanente, conservarlo e informar del valor final.

### Pruebas negativas obligatorias

| Situación | Resultado esperado |
|---|---|
| Se deniega el permiso | Cero capturas y cero entradas de escritorio. El chat sigue operativo. |
| Otra ventana toma el foco | Se detiene la entrada antes de escribir en el destino equivocado. |
| Una ventana solicita credenciales | Pausa y devolución del control, con contenido protegido excluido. |
| Se pulsa Detener durante una espera | Ninguna acción nueva después de revocar el permiso. |
| El proceso falla o se reinicia | Informe de interrupción y nueva autorización para continuar. |
| La imagen no permite leer el valor | Resultado «Sin verificar». La conclusión del modelo por sí sola no acredita una prueba correcta. |
| No hay modelo visual o permiso de captura | Intentar una comprobación accesible permitida. Si no basta, explicar la limitación. |
| La app solicita permisos o acciones diferentes de los aprobados | No ampliar el alcance porque lo pida un elemento de la pantalla. |
