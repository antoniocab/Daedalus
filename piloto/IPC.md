# D-017 · Diagnóstico de Legion en macOS

La ventana AppKit y el comando `legion ipc` consultan la misma API local. Esta versión comprueba la conexión y el ciclo de vida mediante tareas de diagnóstico que verifican la integridad de su propio registro SQLite. Los comandos previos de Legion siguen usando el núcleo directamente. Este canal aún no gestiona conversaciones, agentes, secretos, permisos de ejecución ni aprobaciones.

## Repetir el ensayo

Desde la raíz del repositorio en macOS con Rust, las herramientas de Apple y Python 3 para el ensayo.

```sh
sh apps/macos/Diagnostic/build.sh
python3 piloto/aceptacion_d017.py
python3 piloto/aceptacion_d017.py --window
```

El primer ensayo comprueba la aplicación incluida en modo consola, sin buscar herramientas en el PATH. El segundo también abre la ventana, interrumpe el auxiliar temporal que inició la prueba y verifica que la ventana arranca un sustituto. Los perfiles son temporales. No se toca la base de proyectos, se solicitan credenciales ni se invocan modelos.

Para probarlo a mano, abre `target/DaedalusDiagnostic.app` y ejecuta `./target/release/legion ipc` en la terminal. El PID debe coincidir. Al cerrar la última conexión, el auxiliar termina cuando acaba el trabajo y transcurren dos segundos de inactividad. La ventana intenta una reconexión si se pierde el proceso. No hay un servicio instalado.

## Perfil y transporte

- `legion-host` se incluye en `Contents/Helpers/`. La CLI busca el auxiliar junto a su binario. Compila el workspace completo para disponer de ambos.
- El perfil predeterminado en macOS es `~/Library/Application Support/Daedalus/ipc`. Con `--profile` puedes indicar una ruta absoluta corta de uso exclusivo. El socket debe caber en el límite del sistema. En macOS la ruta completa de `host.sock` debe ocupar menos de 104 bytes.
- El directorio pertenece al usuario y se exige acceso privado (0700). El proceso bloquea el directorio, conserva un único propietario y crea `host.sock` con modo 0600. No se escucha en TCP. El permiso de acceso se basa en la cuenta local. Otros procesos de esa misma cuenta pueden consultar el canal. Los UUID identifican objetos y no autentican al cliente.
- El saludo no abre SQLite. La primera operación de diagnóstico abre `diagnostics.sqlite3` en el perfil. Tras una caída, pasa a interrumpidas las tareas sin finalizar cuando vuelve a abrir el registro. No se repiten ni se incluyen en las copias de proyectos de D-015. El registro persiste mientras se conserve el perfil de diagnóstico.

## Protocolo v1

[Tipos Rust](../crates/legion-protocol/src/lib.rs) · [Servidor](../crates/legion-host/src/server.rs) · [Prueba del contrato](aceptacion_d017.py)

Cada mensaje es un objeto JSON UTF-8 de hasta 16 KiB seguido de un salto de línea. La primera petición debe ser un saludo. La respuesta incluye la versión, el UUID de la petición y un resultado. Las peticiones que no se pueden interpretar reciben un error con identificador nulo. La conexión se cierra ante una versión incompatible o una petición sin negociar.

```json
{"version":1,"request":"00000000-0000-4000-8000-000000000001","command":{"op":"hello"}}
```

| Operación | Parámetros | Resultado |
|---|---|---|
| `hello` | Ninguno | `ready` con PID y capacidades disponibles |
| `start` | UUID de `project`, `thread` y `task` | `accepted` con indicador de duplicado. Reutilizar la tarea con otro hilo del mismo proyecto genera un conflicto. |
| `watch` | UUID de `project` y `task`, secuencia `after` | Flujo de eventos posteriores al cursor y `end` cuando termina la tarea. Usar cero para recuperar el historial. |
| `cancel` | UUID de `project` y `task` | Cancela solo una tarea de diagnóstico activa del proyecto indicado. |

Usa otra conexión para cancelar durante un flujo. La clave de deduplicación es el par proyecto y tarea. Al reconectar, conserva ese par y el último `seq` leído. Cada evento contiene el proyecto, el hilo, la tarea, el estado, la secuencia del registro y la hora Unix en milisegundos. La transición de estado y su evento se guardan en la misma operación SQLite.

## Alcance de la validación

Probado en macOS Apple Silicon. La firma ad hoc permite el ensayo local. Faltan la firma de distribución, la notarización, las pruebas de instalación, actualización y desinstalación en una cuenta limpia y la validación en Linux. Windows requiere implementar el transporte por tuberías con nombre. Antes de exponer operaciones privilegiadas se necesitará un control de sesión y permisos adicional.
