# Recuperar un proyecto con Legion · D-015

El paquete .daedalus sirve para trasladar el trabajo a otra instalación. Funciona sin cuenta de Daedalus, sin servidor y sin llamadas a modelos. Guarda la base activa en disco local. Sincroniza únicamente los paquetes ya verificados.

## Preparar la primera copia

Ejemplo para una terminal de macOS o Linux desde la raíz de Daedalus. Compila con `cargo build --release --locked`. Usa Git y Gitleaks recientes, disponibles en el PATH. Sustituye las rutas por las tuyas. El destino debe existir. Si es un disco externo, comprueba que está montado.

```sh
LEGION="$PWD/target/release/legion"
PROYECTO="$HOME/Documents/daedalus"
DESTINO="/Volumes/Respaldo/Legion"
CLAVE="$HOME/legion.daedalus-key"
"$LEGION" backup keygen "$CLAVE"
"$LEGION" --project "$PROYECTO" backup preview
"$LEGION" --project "$PROYECTO" backup create "$DESTINO" --key-file "$CLAVE"
```

Genera la clave una sola vez. Conserva otra copia de la clave fuera del equipo, separada del paquete y del proyecto, en un almacén seguro. En Unix usa permisos 600. En Windows restringe el acceso mediante permisos de usuario. **Si pierdes la clave, perderás el acceso al paquete.** Una copia en el mismo disco no protege frente a un formateo. Legion confirma la escritura local, no la sincronización de un proveedor externo.

El primer acceso a una base de los esquemas 1 a 10 deja un archivo `*.pre-vN-UUID.sqlite3` junto a ella antes de migrar al esquema 11. Ambos contienen datos legibles. Para volver a la versión anterior, usa el binario anterior con `--db` sobre un duplicado de esa copia. No reemplaces una base activa.

El esquema 11 asigna un UUID a cada objetivo y conserva su hilo de origen cuando existe. Los paquetes nuevos incluyen ambos datos. Al restaurar, identifica el objetivo por la pareja de UUID de proyecto y objetivo. Los números locales y los cursores de eventos pueden cambiar. Vuelve a enumerarlos en el catálogo de destino. Una copia antigua recibe UUID nuevos para los objetivos que carecían de ellos. Legion deja el hilo sin asignar si desconoce su origen.

## Identidad de la carpeta y traslado

Legion conserva el UUID en el paquete portable y verifica la carpeta de destino al restaurar. La evidencia de la carpeta solo se guarda en el catálogo local. Si una carpeta se sustituye, el host rechaza el acceso con `project_identity_conflict`. El contenido de un repositorio puede cambiar normalmente dentro de la misma carpeta.

Cierra el host y los demás clientes antes de cambiar vínculos. Ejecuta `"$LEGION" backup links` y comprueba la ruta y el UUID. Si usas un catálogo personalizado, especifica siempre el mismo `--db`.

| Estado | Qué hacer |
|---|---|
| `verified` | La carpeta coincide. Puedes usar el proyecto. |
| `unverified` | El catálogo anterior carece de evidencia local. Si reconoces el proyecto, confirma la ruta con `"$LEGION" --project "$RUTA" backup bind "$UUID"`. |
| `replaced` | La carpeta cambió. Confirma con `bind` solo si sigue siendo el proyecto original. Si es otro proyecto, usa `"$LEGION" --project "$RUTA" backup separate "$UUID"` para darle un UUID nuevo. |
| `unavailable` | Reconecta la unidad o localiza el original con `"$LEGION" --project "$NUEVA_RUTA" backup move "$UUID"`. |
| `detached` | El historial anterior sigue en el catálogo. Usa `move` con su UUID y la carpeta original para recuperarlo. |

Al confirmar una identidad local diferente se retiran las aprobaciones pendientes y se suspenden las reanudaciones automáticas por cuota. Las aplicaciones de resultado incierto quedan pendientes de reconciliación. Para exportar con `--all` resuelve primero los vínculos pendientes. Mientras tanto puedes exportar cada proyecto verificado por separado.

## Delegación tras restaurar

Cada proyecto recién restaurado empieza con delegación manual, incluso si el original tenía reparto automático. Se recuperan el equipo y las preferencias de esfuerzo. La copia no autoriza ejecutar tareas.

Para volver al reparto automático, revisa el equipo con `mode show` y solicita al host un permiso nuevo con `--issue-cycle run`. Pasa el permiso por la entrada estándar de `cycle policy auto` con el proyecto y perfil de destino. También puedes elegir `propose` o `adaptive`. Repetir la misma importación sobre el mismo destino conserva la elección que hayas hecho después.

## Elegir el contenido

- Por defecto se incluyen el grafo activo, objetivos, eventos, evidencias, propuestas, modo de agentes, política de esfuerzo si existe y el fichero de Discovery si está presente. Se incluyen los hilos locales, también los archivados, los borradores, las referencias a adjuntos y las fuentes de los mensajes. Las referencias no incluyen por sí solas el contenido de los archivos. El historial puede conservar datos que ya no están en el grafo. Las conversaciones que solo guarda el proveedor quedan fuera.
- Añade `--all` a preview o create para incluir todos los proyectos registrados. Consulta sus UUID con `backup list`. Si falta una carpeta, vuelve a conectarla o vincula su nueva ubicación con `"$LEGION" --project "$NUEVA_RUTA" backup move "$UUID"` cuando la anterior ya no exista.
- Añade `--code` tanto a preview como a create para incluir HEAD, ramas locales, etiquetas, sus historiales y los cambios preparados y sin preparar. Para archivos nuevos usa `--extra ruta/relativa` una vez por archivo en copias individuales. Sin Git solo se incluyen los archivos indicados. Evita editar durante la copia.
- Quedan fuera las sesiones de proveedores, los remotos configurados, los hooks locales, el stash y los archivos nuevos sin seleccionar. La versión inicial rechaza conflictos, submódulos y enlaces en el árbol respaldado. El límite es de 128 MiB de JSON, incluida la codificación base64. No se garantiza recuperar el contenido externo de Git LFS.
- Revisa los datos antes de crear la copia. Gitleaks comprueba la memoria, la configuración y, si incluyes código, el historial y los cambios. Puede omitir secretos o detectar falsos positivos. Una credencial escrita en un commit antiguo, una tarea o un archivo puede viajar dentro del paquete. Durante las comprobaciones se usan archivos temporales sin cifrar.

Desde D-024.1 se escribe una envoltura v2 que autentica también la cabecera. Legion mantiene la lectura de v1. Para abrir las copias nuevas hace falta actualizar primero la instalación de destino. El contenido lógico v1 usa una instantánea de SQLite, JSON versionado, huellas SHA-256 de los archivos y cifrado autenticado XChaCha20-Poly1305 con clave aleatoria de 32 bytes. El nombre del archivo revela el alcance, el UUID en copias individuales y la fecha. La salida de inspect muestra el inventario y los nombres de proyecto.

La clave debe ser un archivo regular propio con permisos 0600 o más restrictivos y un solo enlace. En Unix se valida el descriptor abierto. Para preparar y comprobar el historial, Legion usa un directorio privado junto al catálogo. Cada trabajo bloquea su marca antes de hacerla visible y conserva el bloqueo hasta retirar el directorio. Tras una caída, la siguiente operación en ese catálogo que use el espacio puede eliminar los directorios marcados cuyo bloqueo esté libre. Los directorios sin marca se conservan. La restauración usa además una carpeta temporal privada junto al destino para poder renombrarla en el mismo volumen. Si se interrumpe el proceso, revisa esa carpeta antes de eliminar nada.

## Ensayar la recuperación antes de formatear

Elige el paquete que imprimió create. Usa una base de ensayo nueva y una carpeta vacía. Para probar en otro equipo instala Legion y recupera allí la clave por separado.

```sh
PAQUETE="$DESTINO/nombre-del-paquete.daedalus"
"$LEGION" backup inspect "$PAQUETE" --key-file "$CLAVE"
ENSAYO="$(mktemp -d)"
mkdir "$ENSAYO/proyecto"
"$LEGION" --db "$ENSAYO/prueba.sqlite3" --project "$ENSAYO/proyecto" backup restore "$PAQUETE" --key-file "$CLAVE"
"$LEGION" --db "$ENSAYO/prueba.sqlite3" --project "$ENSAYO/proyecto" goal list
```

Para un lote añade `--id UUID` a restore por cada proyecto. Por defecto solo se importa memoria. Puedes recuperar el código por tu cuenta y apuntar a esa carpeta. Si HEAD difiere, se muestra un aviso. Para recuperar también los archivos desde un paquete con código, añade `--code` desde la primera restauración y comprueba `git status`, `git diff` y `git diff --cached`. Para extraer solo la configuración junto a la memoria usa `--config`. Ambas opciones requieren un directorio vacío. Revisa el código y la configuración antes de ejecutar cualquier tarea.

Para la recuperación definitiva usa el proyecto real y omite `--db` si usas la base predeterminada. Se conserva el UUID. Para crear una copia independiente en la misma base añade `--fork`. Legion rechaza mezclar proyectos y reconoce una importación idéntica en la misma carpeta. Los identificadores numéricos de tareas pueden cambiar. Las tareas manuales en cola quedan pausadas. Los ciclos en cola, en ejecución o en pausa se importan como interrumpidos (`failed`). La copia conserva el historial y excluye los puntos de continuación y los temporizadores de cuota. Revisa el objetivo y el estado del proyecto antes de iniciar otro ciclo con una clave nueva. No se repiten llamadas al restaurar.

Consulta `cycle show ID` para revisar de nuevo una propuesta pendiente. La aprobación anterior caduca y se valida la base antes de aplicar. Vuelve a autenticar los proveedores cuando sea necesario.

## Comprobar el chat recuperado

Con la base de ensayo restaurada, consulta los hilos y recupera una página del historial. Sustituye ID por el UUID del hilo.

```sh
"$LEGION" --db "$ENSAYO/prueba.sqlite3" --project "$ENSAYO/proyecto" thread list
"$LEGION" --db "$ENSAYO/prueba.sqlite3" --project "$ENSAYO/proyecto" thread list --archived
"$LEGION" --db "$ENSAYO/prueba.sqlite3" --project "$ENSAYO/proyecto" thread resume ID --after 0 --limit 100
```

Comprueba las fuentes, el borrador y la secuencia de cada evento. Para avanzar, pasa el último `seq` leído a `--after` hasta llegar a `last_seq`. Un turno que se restauró a mitad de respuesta queda interrumpido y conserva los fragmentos. Reanudar la lectura no vuelve a llamar al proveedor.

La [prueba de aceptación D-018.5](../tests/contracts/acceptance.rs) crea una copia cifrada temporal de dos proyectos, retira la instalación de origen y restaura cada UUID dos veces en otra instalación para comprobar la idempotencia. Verifica los datos en ambos proyectos y continúa cada conversación con Cabra. Desde la raíz en macOS, con Git y Gitleaks en el PATH, ejecuta la batería local sin cuentas externas.

```sh
cargo build --workspace --locked
cargo test --locked -p legion-host --test contracts -- --include-ignored --test-threads=1
```

## Programar y verificar

Configura launchd, cron o el Programador de tareas para invocar cada hora el equivalente de este comando con rutas absolutas y el PATH adecuado.

```sh
"$LEGION" --project "$PROYECTO" backup create "$DESTINO" --key-file "$CLAVE" --scheduled --every-hours 6 --keep-days 30
```

Si recibes `profile_busy`, espera a que el host [libere el perfil](IPC.md#mantenimiento). Cada ejecución ordena las copias automáticas candidatas por la fecha del nombre para consultar primero las más recientes. Solo el contenido autenticado determina el alcance y la fecha. La búsqueda termina en cuanto encuentra una copia válida del mismo alcance dentro del intervalo, sin aceptar fechas futuras. Si hace falta crear una copia, se examina todo el grupo. Tras escribir y volver a abrir la nueva copia, elimina las automáticas verificadas de ese grupo que superan la retención. Las manuales se conservan. Si cambias la selección, la clave o el conjunto de proyectos de un lote, revisa los grupos anteriores por separado. Guarda la salida del planificador para detectar fallos. El comando por sí solo no instala un servicio.

Ejecuta `python3 piloto/aceptacion_d015.py` desde la raíz después de compilar en release para repetir el ensayo aislado. Validado en macOS. Falta validar la restauración cruzada con Windows y Linux.
