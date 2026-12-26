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

El permiso permite gestionar el registro de esa raíz. La ejecución de agentes requiere permisos propios. El host asigna el identificador de instancia y la referencia de perfil por adaptador en su catálogo. Dos proyectos que usan Codex en el mismo catálogo comparten esa referencia. Un alias repetido con idénticos parámetros devuelve el mismo registro. Para cambiar los parámetros hay que retirar la instancia y registrarla de nuevo. Se admiten hasta 12 instancias por proyecto para mantener acotada la respuesta del protocolo.

- Cada instancia conserva rol, modelo y esfuerzo compatibles con el contrato del proveedor. El rol predeterminado es `chat`. Con `--thread UUID` se vincula un hilo del mismo proyecto. Si desaparece, la instancia queda en estado `detached`.
- El host puede autorizar nombres concretos con `LEGION_CODEX_PROFILES=small,review` antes de arrancar. Para `--config-profile small` comprueba que existe el archivo regular `$CODEX_HOME/small.config.toml`, con `$HOME/.codex` como directorio predeterminado. No lee el contenido. Si se retira la autorización o el archivo, la instancia queda como `unavailable`. Los nombres de configuración comparten cuota.
- `located` indica que se ha encontrado el ejecutable. El registro no verifica el inicio de sesión, la identidad de la cuenta, la validez del modelo ni el saldo. No cambia la cuenta activa ni inicia procesos de agentes. Dos catálogos independientes todavía no coordinan reservas.
- Las reservas abiertas se marcan como inciertas al recuperar el catálogo. Se conserva el débito y se bloquea la retirada de la instancia hasta que el motor reciba un cierre fiable. No hay liberación por tiempo transcurrido.
- Se conservan hasta 128 solicitudes detalladas por grupo. Si se llena, el planificador responde `busy` hasta que nuevas lecturas cubran los cargos terminados en todas las ventanas. Cada cargo compactado conserva una clave en SQLite para rechazar repeticiones. Esa tabla de claves puede crecer con el uso.

Para repetir la prueba con dos proyectos temporales y un reinicio del host tras compilar, ejecuta `cargo test --locked -p legion-host --test contracts -- instances:: --ignored`.
