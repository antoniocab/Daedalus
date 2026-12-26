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

La prueba de carrera usa dos conexiones al mismo archivo SQLite y vuelve a abrirlo para verificar persistencia. El prototipo serializa el historial por grupo. Antes de conectarlo al host hay que limitar ese historial manteniendo la deduplicación, resolver reservas inciertas y validar la procedencia de las lecturas. El chat y los ciclos actuales aún no consultan este planificador.
