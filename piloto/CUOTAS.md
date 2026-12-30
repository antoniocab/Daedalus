# D-022.1 · Reservas locales por cuenta

Desde la raíz, ejecuta esta simulación con SQLite en memoria. Cada ejecución empieza vacía. No consulta proveedores ni abre el perfil del usuario.

```sh
cargo run -q --locked -p legion-cli -- quota-simulate <<'JSON'
[
  {"pool":{"provider":"mock","account":"team","group":"all"},"now":100,"action":{"op":"refresh","name":"5h","window":{"duration":18000,"reset_at":18100,"observed_at":100,"ttl":300,"used":8500,"source":"observed"}}},
  {"pool":{"provider":"mock","account":"team","group":"all"},"now":101,"action":{"op":"reserve","request":{"key":"task-a","instance":{"id":"a","project":"alpha","model":"small","role":"worker"},"priority":"important","cost":500}}},
  {"pool":{"provider":"mock","account":"team","group":"all"},"now":101,"action":{"op":"reserve","request":{"key":"task-b","instance":{"id":"b","project":"beta","model":"large","role":"worker"},"priority":"important","cost":500}}}
]
JSON
```

La primera lectura deja un 15 % disponible. La instancia A reserva un 5 % y recibe `granted`. B recibe `protected` porque la política conserva el último 10 % para uso manual. Cada informe muestra el saldo **después** de la decisión. Solo `granted` autoriza una nueva llamada.

## Contrato del simulador

- El grupo se identifica por proveedor, alias de cuenta y grupo de cuota. Usa el mismo grupo para todos los modelos que compartan saldo. Nunca introduzcas credenciales.
- Los porcentajes se expresan en puntos básicos (10 000 equivale al 100 %). Los tiempos absolutos son segundos Unix UTC. La duración y la vigencia de la lectura se miden en segundos.
- Declara cada ventana obligatoria con `{"op":"expect","name":"weekly"}` antes de reservar. Cada `refresh` también registra su ventana. Si falta alguna lectura o ha caducado, la admisión queda bloqueada. El simulador desconoce las ventanas que no se declaran.
- Cada lectura, `observed` o `estimated`, representa el consumo acumulado de toda la cuenta en esa ventana, incluidos los trabajos ya terminados antes de la lectura. Una lectura estimada también puede habilitar reservas en esta simulación. El reinicio comunicado exige una nueva lectura. Todas las ventanas siguen vigentes por separado.
- `cost` es una previsión conservadora común a todas las ventanas. `{"op":"finish","key":"task-a","actual":400}` sustituye la reserva por el gasto hasta que lo cubra una lectura posterior. Cerrar solo cuando se conozca el resultado. Una reserva incierta permanece retenida. Usa `{"op":"status"}` para consultar el saldo.
- `{"op":"configure","policy":{"reserve":1000,"priority":2500,"reduce":5000,"parallel":4}}` reproduce la política inicial. Al 50 % se reduce a la mitad la concurrencia automática, al 25 % se exige prioridad `important` o `manual`. El uso manual respeta el saldo y el máximo de concurrencia. Cada instancia admite una llamada activa.
- Repetir una clave concedida devuelve `duplicate`. Reutilizarla con datos distintos da error. Un reintento real requiere una clave nueva. El simulador acepta hasta 1024 pasos y 1 MiB de JSON.

## Alcance

La prueba de carrera usa dos conexiones al mismo archivo SQLite y vuelve a abrirlo para verificar persistencia. El chat y los ciclos actuales aún no consultan este planificador.

<a id="registro"></a>

## D-022.2 · Registro de instancias del host

Compila con `cargo build --workspace --locked`. En dos ventanas de zsh define el mismo `PERFIL` privado fuera del proyecto y la ruta absoluta de `PROYECTO`. Desde la raíz de Daedalus, arranca en la primera ventana un host nuevo con un permiso de un solo uso por operación de la CLI.

```sh
target/debug/legion-host --profile "$PERFIL" \
  --issue-instances "$PROYECTO" --issue-instances "$PROYECTO" \
  --issue-instances "$PROYECTO" --issue-instances "$PROYECTO"
```

En la segunda ventana define la función y pega un permiso diferente cada vez que lo solicite.

```sh
daedalus_instances() {
  local permiso
  read -rs 'permiso?Permiso de instancias ' || return
  printf '%s\n' "$permiso" | target/debug/legion --host-profile "$PERFIL" \
    --project "$PROYECTO" instances "$@"
}
daedalus_instances register Luna codex --role executor
daedalus_instances register Sol codex --effort low
daedalus_instances list
# Para retirar una instancia, sustituye el UUID por el que devuelve list
# daedalus_instances remove UUID
```

El permiso permite gestionar el registro de esa raíz. La ejecución de agentes requiere permisos propios. Por defecto se usa una referencia compartida por adaptador. Codex también permite seleccionar una cuenta vinculada. Un alias repetido con idénticos parámetros devuelve el mismo registro. Para cambiar los parámetros hay que retirar la instancia y registrarla de nuevo. Se admiten hasta 12 instancias por proyecto para mantener acotada la respuesta del protocolo.

- Cada instancia conserva rol, modelo y esfuerzo compatibles con el contrato del proveedor. El rol predeterminado es `chat`. Con `--thread UUID` se vincula un hilo del mismo proyecto. Si desaparece, la instancia queda en estado `detached`.
- El host puede autorizar nombres concretos con `LEGION_CODEX_PROFILES=small,review` antes de arrancar. Para `--config-profile small` comprueba que existe el archivo regular `$CODEX_HOME/small.config.toml`, con `$HOME/.codex` como directorio predeterminado. No lee el contenido. Si se retira la autorización o el archivo, la instancia queda como `unavailable`. Los nombres de configuración comparten cuota.
- `located` indica que se ha encontrado el ejecutable. El registro sin `--current-account` no verifica el inicio de sesión, la identidad de la cuenta, la validez del modelo ni el saldo. No cambia la cuenta activa ni inicia procesos de agentes. Dos catálogos independientes todavía no coordinan reservas.
- Las reservas abiertas se marcan como inciertas al recuperar el catálogo. Se conserva el débito y se bloquea la retirada de la instancia hasta que el motor reciba un cierre fiable. No hay liberación por tiempo transcurrido.

<a id="reconciliar"></a>
### Reconciliar una reserva tras una caída

Con el mismo perfil y proyecto, usa dos permisos de instancias y la función anterior. Ejecuta `daedalus_instances list`. Si el estado es `uncertain`, comprueba que la llamada anterior ya terminó y revisa el resultado antes de continuar. Si aún puede estar activa, mantén la reserva.

Copia los valores `id` y `reservation` de esa entrada en `daedalus_instances reconcile ID RESERVATION`. La confirmación libera la plaza de ejecución y mantiene íntegro el coste estimado hasta que una lectura posterior lo cubra. No reenvía la petición ni aprueba el parche. El host rechaza una reserva activa, una clave diferente o una confirmación repetida.

- Se conservan hasta 128 solicitudes detalladas por grupo. Si se llena, el planificador responde `busy` hasta que nuevas lecturas cubran los cargos terminados en todas las ventanas. Cada cargo compactado conserva una clave en SQLite para rechazar repeticiones. Esa tabla de claves puede crecer con el uso.

Para repetir la prueba con dos proyectos temporales y un reinicio del host tras compilar, ejecuta `cargo test --locked -p legion-host --test contracts -- instances:: --ignored`.

<a id="usage"></a>

## D-022.3 · Consultar la cuota con `/usage`

Desde D-024.19, `/usage` reúne las [páginas IPC](IPC.md#paginas-ipc) de una única lectura, ordenada por adaptador y perfil. Las ventanas conservan el orden del proveedor. El host procesa `--refresh` una sola vez por informe. Si un cliente antiguo recibe `invalid_request` por el tamaño de la respuesta, puede volver a consultar el saldo en caché con un cliente actualizado.

La CLI devuelve JSON por proyecto. Agrupa los alias que comparten perfil y muestra por separado las ventanas que comunica el proveedor. El recuento local `project_chat_turns` agrupa los turnos de usuario conservados por adaptador. Puede incluir turnos interrumpidos y mensajes de Cabra. No permite inferir tokens, coste ni consumo externo por instancia.

### Ejemplo con Codex

Compila desde la raíz con `cargo build --workspace --locked`. Usa un perfil privado fuera del proyecto y las mismas rutas absolutas en dos terminales de zsh. En la primera, arranca un host nuevo.

```sh
target/debug/legion-host --profile "$PERFIL" \
  --issue-instances "$PROYECTO" \
  --issue-usage "$PROYECTO" \
  --issue-usage-refresh "$PROYECTO"
```

El host imprime tres permisos privados en ese orden. En la segunda terminal, usa primero el de registro, luego el tercero para actualizar y por último el segundo para comprobar la caché.

```sh
daedalus_consulta() {
  local permiso
  read -rs 'permiso?Permiso del host ' || return
  printf '%s\n' "$permiso" | target/debug/legion --host-profile "$PERFIL" \
    --project "$PROYECTO" "$@"
}
daedalus_consulta instances register Luna codex
daedalus_consulta /usage --refresh codex
daedalus_consulta /usage
```

`usage` es un alias de `/usage`. El comando se interpreta en la posición de comando de la CLI. El contenido de un mensaje enviado con `thread send` sigue siendo texto. Cada invocación usa un permiso nuevo. Un permiso de actualización autoriza una sola consulta externa y devuelve también el estado del proyecto. El permiso de lectura accede únicamente a la caché. Los permisos de registro y de ejecución no conceden esos accesos.

### Fuentes

- **Codex.** `--refresh codex` inicia [Codex App Server](https://developers.openai.com/codex/app-server/) por entrada y salida estándar en una carpeta temporal. Usa `account/rateLimits/read` con la sesión predeterminada. Se respeta `ordinary_usage_allowed` cuando se recibe. Si falta, su valor es desconocido. Una configuración alternativa de modelo no identifica otra cuenta.
- **OpenCode Go.** Registra una instancia con `--model opencode-go/ID`. Antes de arrancar el host, define `LEGION_GO_KEY_FILE` con la ruta absoluta de un archivo privado que contenga solo la clave de Go. `--refresh opencode` hace una petición GET al [endpoint oficial de uso](https://opencode.ai/docs/console/go#usage). No reutiliza la clave de la API genérica. Solo se muestra el saldo a instancias con modelo `opencode-go/`. Comprueba que la clave corresponda a la suscripción que quieres medir.
- **Claude Code.** `--refresh claude` lee la última [línea de estado](https://code.claude.com/docs/en/statusline) guardada en `LEGION_CLAUDE_USAGE_FILE`. Para generar ese archivo, define la misma ruta absoluta de salida en los entornos del host y de Claude Code. Usa un archivo dedicado en una carpeta privada fuera del repositorio. Pasa el JSON de la línea de estado por stdin a `python3 /ruta/a/daedalus/piloto/claude_usage.py` desde tu script de estado. El filtro reemplaza el archivo de salida y solo guarda campos numéricos de `rate_limits`. Mantén la salida visual de tu script. Legion no modifica la configuración de Claude.
- **Otros adaptadores.** Cabra muestra `not_metered`. Si no existe una lectura compatible, se muestra `unknown`. El catálogo indica capacidad de lectura con `reported`, sin garantizar disponibilidad ni una identidad verificada.

Los dos archivos opcionales deben pertenecer al usuario y tener permisos privados como `0600`. No pases credenciales en argumentos ni las guardes en el proyecto. El host no envía al proveedor la conversación, nombres de instancias ni estadísticas locales para esta consulta.

### Interpretación

`observed_at`, `checked_at` y `reset_at` se expresan en segundos Unix UTC. En Claude se usa la fecha de modificación del archivo. Cada ventana conserva sus propios porcentajes y puede omitir duración o reinicio. El mes de Go se conserva como mes natural sin convertirlo en una duración fija. No se suman porcentajes. La lectura caduca a los cinco minutos, si llega un reinicio comunicado, si el reloj retrocede antes de la observación o si falla una actualización. La CLI devuelve `refresh_failed` con la fuente que falló y conserva la lectura anterior marcada como `stale`, si existía.

SQLite guarda la última lectura normalizada por referencia de perfil. Una cuenta cambiada fuera de Legion puede tener una lectura anterior en caché. Actualiza tras cambiar de cuenta. El informe es informativo. La gestión automática se activa por separado para cada objetivo.

### Verificación sin proveedores

```sh
cargo build --workspace --locked
cargo test --locked -p legion-runtime usage::
cargo test --locked -p legion-host --test contracts -- usage:: --ignored
```

<a id="perfiles"></a>
## D-022.6 · Perfiles independientes y migración

El esquema SQLite 9 consolida las tablas locales de ciclos, instancias, cuotas y caché. Al abrir un catálogo versionado anterior, Legion crea una copia `*.pre-v8-*.sqlite3` (o la versión de origen correspondiente) junto al archivo. La migración conserva los UUID, las reservas y los tiempos de espera. Las lecturas antiguas de Codex quedan marcadas como caducadas. Un error revierte la transacción. Guarda la copia como información privada y cierra el host antes de restaurar. El modo de diario de SQLite se mantiene.

### Vincular una cuenta de Codex

Usa un host con `--quota-root "$PROYECTO"` y un permiso `--issue-instances "$PROYECTO"` por operación. La función `daedalus_instances` de la sección de registro lee el permiso desde la terminal.

1. Con la sesión de Codex deseada ya activa, ejecuta `daedalus_instances register Luna codex --current-account`. El host consulta las cuotas mediante App Server. No invoca modelos. Para proyectos anteriores, confirma primero que esa sesión corresponde al perfil histórico.
2. Guarda el UUID local del campo `profile`. Los alias de la misma cuenta comparten cuota en todos los proyectos del catálogo. La primera lectura identificada también vincula el perfil predeterminado si aún está sin identificar.
3. Para registrar otra cuenta, inicia tú la sesión correspondiente en Codex y repite el registro con otro alias. Cada cuenta conserva su saldo, sus reservas y su espera por 429. `--config-profile` es un ajuste de configuración y no crea otra cuenta.
4. Añade `--codex-profile UUID` a un objetivo con `--quota`. Si lo omites, se exige el perfil predeterminado. Usa el UUID de perfil, distinto del identificador de instancia. El perfil seleccionado debe tener una instancia compatible en el proyecto.

Legion comprueba el identificador opcional `accountId` de `account/rateLimits/read` antes de cada llamada gestionada de Codex. Conserva una huella SHA-256 con un valor aleatorio propio del catálogo. El identificador original no se escribe en la base ni se devuelve al cliente. `/usage --refresh codex` actualiza la cuenta activa registrada y marca las demás lecturas como caducadas. Si falta la identidad, las lecturas anteriores quedan caducadas.

Hay una sesión activa de Codex a la vez. Legion no cambia cuentas ni inicia sesión. Si la identidad falta o difiere de la esperada, revisa la cuenta, actualiza el saldo y usa `/goal resume ID` para volver a comprobarla. Evita cambiar la sesión externa durante la ejecución. La comprobación y el lanzamiento son operaciones separadas. El chat y los ciclos sin gestión de cuota conservan su comportamiento.

<a id="automatic"></a>
## D-022.4 · Gestión automática en /goal

Por defecto el control sigue siendo manual. Para habilitar la gestión automática hay que autorizar la ruta al arrancar el host y elegir una política en el objetivo. La autorización permite actualizar las lecturas del perfil en segundo plano. El planificador mantiene el host activo mientras haya una espera automática con fecha para una ruta autorizada. Una pausa manual no prolonga el reposo. Consulta el [cierre para mantenimiento](IPC.md#mantenimiento). Repite `--quota-root` para cada proyecto autorizado.

### Ejemplo con Codex en macOS

Usa un perfil de prueba y un proyecto Rust con `src/lib.rs`. Define las rutas absolutas y la función de zsh `daedalus_consulta` de la sección anterior. El último comando utiliza tu cuenta real. Para probar sin gastar cuota usa la prueba al final de esta sección.

En la primera terminal, inicia el host desde la raíz de Daedalus.

```sh
target/debug/legion-host --profile "$PERFIL" --quota-root "$PROYECTO" \
  --issue-cycle run --issue-instances "$PROYECTO"
```

En la segunda terminal, define `MODELO` con el identificador de un modelo disponible en Codex. El primer comando configura el equipo del proyecto. Usa el segundo permiso para registrar la instancia y el primero para lanzar el objetivo.

```sh
target/debug/legion --host-profile "$PERFIL" --project "$PROYECTO" \
  mode team --coordinator codex --worker codex --participate
daedalus_consulta instances register Luna codex
daedalus_consulta /goal "Corrige el fallo de paginación y comprueba las pruebas" \
  --key paginacion-1 --coordinator-model "$MODELO" --worker codex \
  --worker-model "$MODELO" --file src/lib.rs --delegation auto \
  --quota balanced --quota-cost 100
```

### Políticas y límites

| Política | Reserva | Comportamiento |
|---|---|---|
| `balanced` | 10 % | Reduce la concurrencia al llegar al 50 % restante. Con el 25 % o menos solo admite objetivos con `--important`. |
| `saving` | 25 % | Una llamada simultánea. Con el 35 % o menos exige `--important`. |
| `night` | 10 % | Aplica la política equilibrada entre las 22:00 y las 06:00 UTC. |

La prioridad respeta la reserva. `--quota-cost` estima el consumo por intento en puntos básicos (1 a 10000, por defecto 100, equivalente al 1 %). La estimación protege frente a llamadas concurrentes entre lecturas. El consumo real puede ser mayor. El presupuesto de llamadas también cuenta los intentos rechazados por el proveedor.

Con `--quota`, antes de crear o reanudar el objetivo Legion comprueba el coordinador, el ejecutor y cada destino añadido con `--agent`. Los demás integrantes del equipo pueden quedarse sin configurar. Una fuente incompatible devuelve `unsupported_role` y la ausencia de una instancia compatible devuelve `provider_unavailable`. Esta comprobación local no consulta saldos ni sustituye la admisión de cada llamada.

Una propuesta que coincide con otra rechazada tras el formateo se detiene antes de reservar otra revisión. Si dos propuestas distintas reciben el mismo rechazo, ambas revisiones cuentan aunque la segunda deje el objetivo en pausa.

Dentro del perfil seleccionado, Legion elige el primer alias compatible por orden alfabético. OpenCode Go requiere registrar el modelo exacto `opencode-go/…` y configurar `LEGION_GO_KEY_FILE`. Claude usa `LEGION_CLAUDE_USAGE_FILE`. Codex debe confirmar que permite el uso ordinario. La API genérica queda fuera. Comprueba que las fuentes coinciden con la cuenta activa y revisa los ajustes de gasto adicional del proveedor. Claude y OpenCode Go siguen usando una referencia compartida por adaptador.

### Pausa y recuperación

Antes de planificar, implementar, diagnosticar, corregir o revisar, Legion comprueba la ventana más restrictiva. Si los datos faltan o han caducado (cinco minutos), intenta actualizarlos. Si no puede confirmarlos, espera. Cuando se renueva la ventana corta, vuelve a comprobar también las demás.

Un HTTP 429 con `Retry-After` en segundos impone una espera compartida por perfil. Se permite un reintento automático por objetivo dentro del presupuesto. Un segundo rechazo o un límite sin plazo confirmado requiere intervención. Usa `/goal pause ID` para mantener la pausa, `/goal resume ID` para volver a comprobar la cuota o `/goal clear ID` para cancelar. Solicita un permiso de ejecución por operación.

Si una CLI encadena varias respuestas, Legion usa el último estado HTTP o JSON reconocido. En una respuesta HTTP solo acepta un `Retry-After` numérico en las cabeceras de ese mismo 429. Si el primer intento devuelve 503 con 90 segundos y el último devuelve 429 con 2 segundos, toma 2. Si el JSON final repite el código 429, se conserva el plazo del último bloque HTTP. Un nuevo bloque HTTP reemplaza al anterior incluso si repite el código. La API genérica también interpreta el plazo en segundos sin habilitar la gestión automática de cuotas. Una fecha, un valor duplicado o una línea en el cuerpo no autorizan un reintento automático. Sin estado estructurado, los mensajes explícitos de límite agotado permiten detectar la cuota. Una comprobación satisfactoria como `quota check passed` no activa una pausa.

Puedes desconectar el cliente. Si reinicias el host, conserva el perfil, la ruta autorizada y la configuración del proyecto. Legion comprueba la base de trabajo antes de retomar la etapa guardada. Dentro de cada objetivo gestionado las subtareas se ejecutan en serie, incluso en modo adaptativo. La aprobación final sigue siendo manual. El chat y los ciclos fijos quedan fuera.

<a id="reanudacion-segura"></a>
### D-024.18 · Presupuesto y memoria al reanudar

Con `--call-budget 3`, planificar, implementar y revisar agotan exactamente los tres intentos. Si pausas dos veces antes de autorizar la revisión, todavía queda un intento para revisar. Las consultas de saldo y las pausas previas a la autorización no consumen intentos. El host registra la autorización, la reserva, el contador y sus eventos en una sola transacción antes de dar paso al trabajador. Un 429 sí consume un intento.

Si el host cae después de autorizar el envío, es posible que el proveedor ya haya recibido la solicitud. Legion conserva el cargo y bloquea la repetición automática. Reconciliar la instancia libera la plaza y deja el objetivo bloqueado para que revises el resultado.

Sin `--recall`, los cambios del grafo no afectan a la reanudación. Con `--recall`, se guarda una huella de los resultados seleccionados, incluso si la búsqueda no tuvo coincidencias. Al salir de la espera de cuota, el host repite la búsqueda antes de arrancar al trabajador. Si el resultado cambia o falta la huella en una espera antigua y su punto de control, el historial muestra `memory_conflict`. El objetivo queda en `quota_hold`, sin envío ni cuenta atrás.

Para volver a comprobar la selección original, usa `/goal resume ID`. Si quieres usar la memoria nueva, cancela el objetivo anterior con `/goal clear ID` y crea uno nuevo.

### Prueba sin credenciales ni modelos

```sh
cargo build --workspace --locked
cargo test -p legion-cli --test cycle --locked -- hosted::budget --ignored --test-threads=1
```
