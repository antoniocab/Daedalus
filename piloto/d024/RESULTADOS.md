# D-024 · Resultados locales en macOS arm64

Motor `0.1.0-dev` de [cc0f644](https://github.com/antoniocab/Daedalus/commit/cc0f644). [Procedimiento reproducible](README.md). Ejecución automática de 50 rondas con binarios release, dos proyectos simultáneos y adaptadores simulados.

- 252 pruebas del workspace superadas, incluidas las de recuperación e integridad que se omiten por defecto. Sin fallos ni pruebas omitidas.
- 100 objetivos distintos, 50 aplicaciones únicas, 49 rechazos y una cancelación. Los 50 intentos de aplicar por segunda vez fueron denegados. Cada solicitud repetida conservó su identificador.
- Se observaron cuatro ejecutores concurrentes por ronda. Ningún PID muestreado seguía vivo tras finalizar el ensayo. El registro de errores del host quedó vacío. SQLite pasó los controles de integridad, referencias y ausencia de los comprobantes emitidos.
- 467 muestras en 119.33 segundos, incluidas las cien lecturas finales. Ninguna muestra detectó un socket IP del árbol del host. El ensayo separado con bloqueo de red y receptor de control también pasó.

## Recursos

Máximos muestreados del árbol, posiblemente en instantes distintos. 422144 KiB de RSS, 38.7 % de CPU según ps, 13 procesos y 104 descriptores. Las filas siguientes corresponden al reposo.

| Ronda | RSS (KiB) | SQLite (KiB) | CPU (%) | CPU acumulada (min:s) | Procesos | Descriptores |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 7264 | 204 | 0.2 | 0:00.01 | 1 | 9 |
| 1 | 8352 | 212 | 0.1 | 0:00.04 | 1 | 9 |
| 5 | 8656 | 280 | 0.1 | 0:00.19 | 1 | 9 |
| 10 | 8848 | 372 | 0.1 | 0:00.36 | 1 | 9 |
| 20 | 9072 | 524 | 0.1 | 0:00.72 | 1 | 9 |
| 30 | 9312 | 676 | 0.1 | 0:01.08 | 1 | 9 |
| 40 | 9536 | 836 | 0.1 | 0:01.45 | 1 | 9 |
| 45 | 9632 | 912 | 0.1 | 0:01.63 | 1 | 9 |
| 50 | 9744 | 996 | 0.1 | 0:01.81 | 1 | 9 |
| 100 lecturas | 9744 | 996 | 0.1 | 0:01.90 | 1 | 9 |

## Investigación de memoria

Tras diez rondas exploratorias se observó una subida del RSS en reposo. Se repitió el ensayo desde cero durante 50 rondas y se añadieron cien consultas de historial sin nuevas tareas. El RSS creció 2480 KiB entre el inicio y la última ronda. Entre las rondas 10 y 50 aumentó 896 KiB, mientras SQLite creció 624 KiB. Las cien consultas adicionales dejaron ambos valores sin cambios. En todos los reposos hubo un proceso y nueve descriptores.

La subida coincide con la acumulación de historial y podría incluir páginas de la caché SQLite. Las mediciones no atribuyen la memoria a una causa concreta ni demuestran que se estabilice en sesiones largas. Antes de declarar estable el motor conviene repetir con una base mayor que la caché y comparar las asignaciones retenidas.

## Límites de aceptación

Las 50 rondas anteriores fueron automáticas. En una ejecución aparte se aisló en memoria la primera ronda interactiva y se ajustó el recuento esperado a dos objetivos. Se omitió la ronda de cancelación para evitar aplicar B. Ambas propuestas superaron sus pruebas. Tras la decisión del usuario, Legion aplicó A una vez (4 + 3 = 7), denegó repetirla con `not_active` y rechazó B (5 + 3 = 8). Los dos archivos de B conservaron su contenido inicial. SQLite registró un objetivo aplicado y uno rechazado.

Los ensayos anteriores usaron simuladores sin credenciales de proveedores. La prueba siguiente se ejecutó por separado con las cuentas autorizadas.

<a id="trafico-real"></a>
## Tráfico real de Codex y OpenCode Go

Se utilizó el host de Legion en modo release de la misma revisión. Cada cliente recibió un turno con esfuerzo `low` en un proyecto temporal vacío, sin historial, archivos, herramientas ni fuentes de memoria. El mensaje pedía responder únicamente `CABRA OK`. Ambos turnos produjeron la secuencia `user → delta → completed` y la respuesta exacta. Cada ejecutable se lanzó una vez. Legion no reenvió ninguna petición.

| Cliente y modelo | Tiempo hasta completar | Muestras del host / trabajador / cliente | Destinos compatibles con el DNS local |
| --- | ---: | ---: | --- |
| Codex CLI 0.180.0-alpha.5.1 · `gpt-6-luna` | 3,26 s | 76 / 58 / 55 | Dos IP públicas TCP 443 compatibles con `chatgpt.com` y `ab.chatgpt.com` |
| OpenCode CLI 2.5.1 · `opencode-go/deepseek-v4.1-flash-fast` | 2,23 s | 59 / 41 / 38 | Una IP pública TCP 443 compartida por `opencode.ai` y `api.opencode.ai`, además de sockets no públicos del cliente |

### Interpretación

- **Legion.** Ninguna muestra mostró sockets IP del host o del trabajador de chat. El cliente de prueba se comunicó con Legion mediante socket Unix. Los registros de error del host quedaron vacíos y el comprobante de sesión no apareció en el volcado SQLite de ninguno de los ensayos.
- **Codex.** El destino de ChatGPT es compatible con el servicio del modelo. El ejecutable instalado contiene referencias a inicialización y métricas bajo `ab.chatgpt.com`. El muestreo no permite determinar si se enviaron métricas, qué ruta se utilizó ni el contenido de esa conexión adicional.
- **OpenCode Go.** El catálogo local identifica `opencode.ai` como destino de inferencia de Go. La IP también coincidió con `api.opencode.ai`. Los sockets no públicos son compatibles con el modo `--standalone`, que inicia un servidor privado. No se determinó su propósito exacto.

### Método y límites

Se calibró el observador con un puerto local por simulador. En la prueba real se usó un perfil nuevo por proveedor, un permiso `--issue-chat` y una única orden `send_provider`. Un lanzador temporal comprobó el esfuerzo y bloqueó segundas invocaciones. Se usó Codex efímero en modo de solo lectura y OpenCode con título fijo, sesión archivada y actualización automática y descarga del catálogo desactivadas.

Se agruparon los procesos por parentesco con `ps` y se muestrearon los sockets TCP y UDP con `lsof` durante el turno y unos 650 ms después. Las direcciones se contrastaron con resoluciones DNS antes y después del ensayo. Los dominios son atribuciones probables, ya que varios servicios pueden compartir una dirección. No se interceptó TLS. Una muestra puede omitir conexiones breves y no cubre envíos diferidos fuera de la ventana. El recuento corresponde a turnos de Legion, sin visibilidad de eventuales reintentos internos o peticiones auxiliares de cada cliente. No se midió el saldo facturado.

La aceptación local de D-024 queda cerrada con estas limitaciones. La segunda auditoría independiente D-024.1 sigue pendiente.

## D-024.5 · Carga y reposo con dos tamaños de catálogo

Se ejecutaron dos series consecutivas en macOS arm64 con el motor de D-024.5 sobre `a69f721`, en modo release. Cada serie usó su propio host, base temporal, dos proyectos y tres adaptadores simulados. La primera empezó con 20.000 hechos y leyó una clave distinta del grafo por ronda. La segunda empezó vacía. [Comandos y método](README.md).

| Ronda | RSS con 20.000 hechos (KiB) | SQLite (KiB) | RSS sin precarga (KiB) | SQLite (KiB) |
| --- | ---: | ---: | ---: | ---: |
| 0 | 6480 | 6916 | 7232 | 204 |
| 1 | 10544 | 6932 | 8448 | 212 |
| 5 | 10992 | 6988 | 8768 | 280 |
| 10 | 11120 | 7084 | 9040 | 372 |
| 20 | 11184 | 7224 | 9264 | 524 |
| 30 | 11200 | 7384 | 9472 | 672 |
| 40 | 11216 | 7560 | 9712 | 840 |
| 45 | 11216 | 7660 | 9824 | 912 |
| 50 | 11216 | 7724 | 9952 | 1004 |
| 100 lecturas | 11216 | 7724 | 9952 | 1004 |

En cada serie se aplicaron 50 propuestas, se rechazaron 49 y se canceló una. En los 102 puntos de reposo y tras las dos tandas de cien lecturas quedó un proceso con nueve descriptores. No sobrevivió ningún PID observado al cierre de su serie. Ambas bases superaron los controles de integridad y claves externas. Los registros de errores quedaron vacíos.

| Serie | Segundos | Muestras | Pico RSS del árbol (KiB) | Máximo de procesos | Máximo de descriptores |
| --- | ---: | ---: | ---: | ---: | ---: |
| 20000 hechos iniciales | 123.35 | 478 | 328096 | 13 | 108 |
| 0 hechos iniciales | 122.24 | 481 | 408736 | 13 | 87 |

En la serie con precarga, el cambio de RSS en reposo entre las rondas 10 y 50 fue de +96 KiB y durante las cien lecturas finales fue de +0 KiB. En la serie sin precarga, el cambio de RSS en reposo entre las rondas 10 y 50 fue de +912 KiB y durante las cien lecturas finales fue de +0 KiB. La diferencia entre series puede incluir el efecto de las consultas al grafo, las cachés y el asignador. No se midieron las asignaciones retenidas. Estos datos no identifican una causa ni permiten descartar una fuga en sesiones más largas.

### Repetición con la corrección final del chat

Tras corregir la creación de directorios al recuperar conversaciones IPC, se recompiló el motor y se repitieron 50 rondas con 20.000 hechos. La memoria residente en reposo pasó de 11040 KiB en la ronda 10 a 11088 KiB en la ronda 50 y quedó en 11088 KiB tras cien lecturas. El host volvió a un proceso y nueve descriptores en cada reposo. Se recogieron 476 muestras en 121.46 segundos. Las tres series suman 150 rondas y 300 objetivos.

<a id="d0246"></a>
## D-024.6 · Aceptación del motor local

Candidato [c12c8e0](https://github.com/antoniocab/Daedalus/commit/c12c8e08767c3a1613feebd175d9db54427890df), con el mismo código Rust que [fa4874b](https://github.com/antoniocab/Daedalus/commit/fa4874bf3eb60e58bb05cdb183a8ce00766061dd). Versión `0.1.0-dev`. Entorno local macOS 27.3.1 arm64, Rust 1.100.1 y Gitleaks 8.30.1. El [procedimiento](README.md) usó dependencias en caché, agentes simulados y proyectos temporales. La verificación local incluyó el historial con Gitleaks, el formato, Clippy, la compilación con Cargo.lock y 275 pruebas sin fallos ni omisiones.

| Punto | Evidencia local |
| --- | --- |
| 001 | `uncertain_patch_requires_fresh_scoped_confirmation_then_unblocks_peer` comprueba la confirmación de un parche incierto y la continuación de otro. También se ensayó la caída tras aplicar y antes de registrar. |
| 002 | `d243_resume_recovers_memory` y `d243_changed_memory_stays_paused` recuperan los hechos o conservan la pausa si cambió el contexto. |
| 003 | D-014 verificó Rust, Python y Node en automático, manual y asistido. Distinguió comando prohibido y herramienta permitida ausente. |
| 004 | `connection_limit_is_typed_and_capacity_returns` verificó el rechazo de la conexión 33 y la recuperación de capacidad. |
| 005 | `d243_clock_on_start`, `d243_clock_on_continue` y `d243_clock_on_switch` verificaron el fallo del reloj antes de lanzar agentes. |
| 006 | Los contratos de selección de equipo, persistencia por proyecto y configuración IPC comprobaron perfiles con espacios y mayúsculas. |
| 007 | `locks_are_bounded_and_recovery_respects_a_live_writer` conservó el bloqueo activo durante la recuperación. |
| 008 | `quota_needs_a_status_or_provider_signal` distinguió un error de cuota de un contador ordinario. |
| 009 | `provider_group_is_reaped_on_timeout_and_overflow` y las pruebas de cancelación paralela verificaron la terminación de los descendientes del grupo. |
| 010 | D-024 repitió la medición de memoria, procesos y descriptores con 20.000 hechos sintéticos. |

D-015 comprobó cifrado, rechazo de clave errónea, restauración idempotente, historial Git, recuperación tras interrupción y aislamiento entre proyectos. D-016 recuperó 3 y 12 relaciones de un grafo de 15.000 hechos, con respuestas de 378 y 1.669 bytes dentro del límite de 2.048.

En D-024 se aplicaron 50 propuestas, se rechazaron 49 y se canceló una en 121,76 segundos. Se recogieron 474 muestras. El RSS en reposo pasó de 11.040 KiB en la ronda 10 a 11.104 KiB en la 50 y permaneció en 11.104 KiB tras cien lecturas. Cada reposo registró un proceso y nueve descriptores. Los dos proyectos compartían un catálogo SQLite que pasó los controles de integridad y claves externas.

### Alcance y límites

- Las cifras de esta sección corresponden a la ejecución local en macOS arm64.
- El muestreo no atribuye la memoria retenida a una causa concreta. Quedan por medir sesiones más largas y procesos que abandonen su grupo explícitamente.
- Las pruebas no consumen cuota de IA. La autenticación, los límites comerciales y los cambios de versión de proveedores reales requieren ensayos específicos con cuentas autorizadas.
- Windows, Linux, la interfaz de escritorio y el acceso real a Computer Use quedan fuera de esta aceptación. Se conserva la versión de desarrollo hasta revisar los resultados.

### Repetición con D-024.9

El [candidato D-024.9](https://github.com/antoniocab/Daedalus/commit/2d7ecdf487778340b56c20680d0b8bca1a68d9a4) superó la aceptación local con 281 pruebas, sin fallos ni omisiones, y los cuatro pilotos. El árbol ensayado fue `16d9f143b760305af887ec4811e5a85b8eee11e8`. Solo se añadió el resultado al plan antes del commit.

En 50 rondas con dos proyectos y 20 000 hechos, Legion aplicó 50 propuestas, rechazó 49 y canceló una en 122,46 segundos. Las comprobaciones de integridad y claves foráneas de SQLite pasaron. Tras 100 lecturas adicionales se mantuvo el tamaño de la base y quedó un proceso con 11 232 KiB de RSS y nueve descriptores.

<a id="d-02414"></a>
## D-024.14 · Aceptación local antes de M3

Legion `0.1.0-dev` sobre [15fde5c](https://github.com/antoniocab/Daedalus/commit/15fde5c073a8ca2b937635aa5606ad7454320b8f) con los cambios locales de D-024.14. El [procedimiento](README.md) produjo la misma huella SHA-256 del diff de fuentes y pilotos antes y después del ensayo, `5e82579c2232e01106eaed0122ef5767699f3283f037f785ac63718542760f77`. Para contrastarla después del commit, sustituir HEAD en el comando del diff por `15fde5c` sobre el árbol de D-024.14.

Entorno local con macOS 27.3.1 arm64, Rust y Cargo 1.100.1, Python 3.9.6, Node 26.13.0 y Gitleaks 8.30.1. Gitleaks revisó 67 commits y el diff local sin hallazgos. Formato, compilación bloqueada, Clippy con avisos como errores y 295 pruebas del workspace superados, sin omisiones. La aplicación de diagnóstico compiló con firma local verificable y declaró la misma versión del motor que su host.

| Piloto | Evidencia |
|---|---|
| D-014 | Rust, Python y Node en automático, manual y asistido con asesor simulado. |
| D-015 | Restauración cifrada, delegación manual, aprobación renovada, aislamiento y repetición de importaciones. |
| D-016 | Consultas de 3 y 12 relaciones, con 378 y 1.669 bytes y medianas de 10,45 y 31,91 ms respectivamente. |
| D-024 | 20.000 hechos sintéticos y dos proyectos durante 50 rondas. 100 objetivos, 50 aplicaciones únicas, 49 rechazos y una cancelación. |

El piloto D-024 tardó 119,92 segundos y recogió 467 muestras. Se denegaron las 50 reaplicaciones. En la última ronda terminaron los dos proveedores de A antes de liberar la barrera y B siguió en ejecución. SQLite superó las comprobaciones de integridad y referencias. El host cerró sin errores registrados y ningún proceso muestreado seguía vivo al finalizar.

Los máximos observados del árbol fueron 423.248 KiB de RSS, 39,8 % de CPU, 13 procesos y 95 descriptores. Tras cien lecturas finales permanecían un proceso, 9 descriptores y 11.296 KiB de RSS. La base conservó sus 7.720 KiB. Son mediciones locales con simuladores, sin el coste de cargar modelos reales.

**Decisiones.** Puede iniciarse M3. El motor local cumple los criterios técnicos del candidato para macOS arm64. Publicar una alpha requiere una decisión de distribución aparte. El ensayo no certifica proveedores reales, memoria física liberada por Ollama, automatización del escritorio ni otras plataformas.

<a id="d-02424"></a>
## D-024.24 · Aceptación final del motor local

**Apto para integrar M3 en macOS arm64.** Legion `0.1.0-dev` en [9b3bf344f850458dd24f4c38b61119d23c3b894a](https://github.com/antoniocab/Daedalus/commit/9b3bf344f850458dd24f4c38b61119d23c3b894a). Los archivos versionados coincidían con el commit antes y después de las pruebas. [Procedimiento](README.md) con `LEGION_ROUNDS=50 bash piloto/d024/accept.sh` y perfiles temporales.

**Entorno.** macOS 27.3.1 arm64, Rust y Cargo 1.100.1, Clippy 0.1.100, rustfmt 1.11.0, Git 2.54.0, Python 3.9.6, Node 26.13.0 y Gitleaks 8.30.1. Pasaron formato, compilación con Cargo.lock, Clippy con avisos como errores y compilación de distribución del host y la CLI. Gitleaks revisó 77 commits sin hallazgos.

**344 pruebas superadas**, incluidas 107 de contrato, cero fallos y cero omisiones. Se incluyeron las pruebas marcadas como ignoradas.

| Piloto | Resultado |
|---|---|
| D-014 | En automático, manual y asistido se acreditaron dos pruebas de Node, dos de Python y una de Rust. El ciclo mixto llegó a revisión en una copia temporal. |
| D-015 | Restauración cifrada e idempotente, rechazo de clave errónea, recuperación de Git, aislamiento y renovación de aprobaciones. |
| D-016 | Medianas de 9,64 ms para 3 relaciones (378 bytes) y 30,54 ms para 12 (1.669 bytes). |
| D-024 | 20.000 hechos sintéticos, 50 rondas y 100 objetivos en 117,62 s. Cuatro ejecutores simulados concurrentes por ronda. |

### Decisiones y recursos

En las primeras 49 rondas se aplicó A y se rechazó B. En la última se canceló A, se comprobó la salida de sus dos ejecutores mientras B seguía en marcha y se aplicó B. Las 100 solicitudes duplicadas devolvieron su objetivo original. Cada aplicación produjo un único evento y se denegaron los 50 intentos de repetirla. Los proyectos rechazados o cancelados conservaron sus archivos originales.

| Medición | RSS (KiB) | Procesos | Descriptores | SQLite (KiB) |
|---|---:|---:|---:|---:|
| Reposo inicial | 6.736 | 1 | 9 | 6.936 |
| Tras 50 rondas | 11.504 | 1 | 9 | 7.856 |
| Tras 100 lecturas adicionales | 11.504 | 1 | 9 | 7.856 |

En 458 muestras, los máximos observados del árbol fueron 331.424 KiB de RSS, 41,2 % de CPU, 13 procesos y 89 descriptores. Las lecturas finales mantuvieron el tamaño de SQLite y la RSS. SQLite superó las comprobaciones de integridad y claves foráneas. El host dejó cero bytes en stderr y ningún proceso observado seguía vivo tras el cierre.

### Regresiones y cliente del protocolo

El [contrato de dos proyectos](../../tests/contracts/session/dynamic.rs) abrió ambos repositorios, usó terminales, editó un archivo y confirmó cambios de Git con permisos por proyecto. Tras desconectar y renovar el controlador se recuperó el mismo host sin permisos activos. El cliente comprobó las acciones disponibles en revisión y rechazó la propuesta. Se denegó repetir la decisión y el archivo original permaneció intacto. En el piloto de 50 rondas, la CLI consultó las propuestas con `cycle show` antes de decidir.

| Entrega | Comprobación superada |
|---|---|
| D-024.15 | Sustituir la carpeta impide heredar su historial. |
| D-024.16 | Rotar el controlador invalida la conexión anterior y sus permisos. |
| D-024.17 | Cada pausa ofrece sus acciones y solo las esperas programadas muestran fecha. |
| D-024.18 | Se comprueba de nuevo la memoria antes de planificar al reanudar por cuota. |
| D-024.19 | La paginación conserva el consentimiento exacto de adjuntos y permite seguir tras rechazar un archivo excesivo. |
| D-024.20 | Un recibo dañado no bloquea el segundo proyecto. El cierre reintenta solo la persistencia tras salir el proceso. |
| D-024.21 | Un borrador sobrevive al reinicio y rechaza escrituras tardías. Un fallo de refresco conserva el cambio de instancia confirmado. |
| D-024.22 | Se descuentan omisiones y fallos esperados. rustfmt respeta la edición de cada paquete. |
| D-024.23 | Cierre y copia en frío tras cancelar la última espera, temporales concurrentes, bloqueo de Git, cursores futuros y bifurcación de 30.000 eventos. |

Como comprobación adicional, `sh apps/macos/Diagnostic/build.sh` verificó la firma local y `python3 piloto/aceptacion_d017.py` comprobó dos proyectos, recuperación tras caída, cierre y reconexión del cliente Swift de diagnóstico. El cliente recuperó PID y cursor sin heredar permisos.

**Límites.** Los proveedores fueron simulados. Este ensayo no acredita cuotas o respuestas de servicios reales, liberación física de RAM por Ollama, Computer Use real, la interfaz completa ni Windows o Linux. El catálogo compartido puede retrasar consultas durante bifurcaciones grandes. La estabilidad observada se limita a este ensayo. La decisión de etiquetar y distribuir `0.1.0-alpha.1` queda pendiente.
