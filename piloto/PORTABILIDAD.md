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

El primer acceso a una base de los esquemas 1 a 6 deja un archivo `*.pre-vN-UUID.sqlite3` junto a ella antes de migrar al esquema 7. Ambos contienen datos legibles. Para volver a la versión anterior, usa el binario anterior con `--db` sobre un duplicado de esa copia. No reemplaces una base activa.

## Elegir el contenido

- Por defecto se incluyen el grafo activo, objetivos, eventos, evidencias, propuestas, modo de agentes, política de esfuerzo si existe y el fichero de Discovery si está presente. El historial puede conservar datos que ya no están en el grafo. Las conversaciones que solo guarda el proveedor quedan fuera.
- Añade `--all` a preview o create para incluir todos los proyectos registrados. Consulta sus UUID con `backup list`. Si falta una carpeta, vuelve a conectarla o vincula su nueva ubicación con `"$LEGION" --project "$NUEVA_RUTA" backup move "$UUID"` cuando la anterior ya no exista.
- Añade `--code` tanto a preview como a create para incluir HEAD, ramas locales, etiquetas, sus historiales y los cambios preparados y sin preparar. Para archivos nuevos usa `--extra ruta/relativa` una vez por archivo en copias individuales. Sin Git solo se incluyen los archivos indicados. Evita editar durante la copia.
- Quedan fuera las sesiones de proveedores, los remotos configurados, los hooks locales, el stash y los archivos nuevos sin seleccionar. La versión inicial rechaza conflictos, submódulos y enlaces en el árbol respaldado. El límite es de 128 MiB de JSON, incluida la codificación base64. No se garantiza recuperar el contenido externo de Git LFS.
- Revisa los datos antes de crear la copia. Gitleaks comprueba la memoria, la configuración y, si incluyes código, el historial y los cambios. Puede omitir secretos o detectar falsos positivos. Una credencial escrita en un commit antiguo, una tarea o un archivo puede viajar dentro del paquete. Durante las comprobaciones se usan archivos temporales sin cifrar.

El formato v1 usa una instantánea de SQLite, JSON versionado, huellas SHA-256 de los archivos y cifrado autenticado XChaCha20-Poly1305 con clave aleatoria de 32 bytes. El nombre del archivo revela el alcance, el UUID en copias individuales y la fecha. La salida de inspect muestra el inventario y los nombres de proyecto.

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

Para la recuperación definitiva usa el proyecto real y omite `--db` si usas la base predeterminada. Se conserva el UUID. Para crear una copia independiente en la misma base añade `--fork`. Legion rechaza mezclar proyectos y reconoce una importación idéntica en la misma carpeta. Los identificadores numéricos de tareas pueden cambiar. Las tareas en cola quedan pausadas y las activas se registran como interrumpidas. Consulta `cycle show ID` para revisar de nuevo una propuesta pendiente. La aprobación anterior caduca y se valida la base antes de aplicar. Vuelve a autenticar los proveedores cuando sea necesario.

## Programar y verificar

Configura launchd, cron o el Programador de tareas para invocar cada hora el equivalente de este comando con rutas absolutas y el PATH adecuado.

```sh
"$LEGION" --project "$PROYECTO" backup create "$DESTINO" --key-file "$CLAVE" --scheduled --every-hours 6 --keep-days 30
```

Cada ejecución comprueba si ya existe una copia automática reciente del mismo alcance. Tras escribir y volver a abrir la nueva copia, elimina las automáticas verificadas de ese grupo que superan la retención. Las manuales se conservan. Si cambias la selección, la clave o el conjunto de proyectos de un lote, revisa los grupos anteriores por separado. Guarda la salida del planificador para detectar fallos. El comando por sí solo no instala un servicio.

Ejecuta `python3 piloto/aceptacion_d015.py` desde la raíz después de compilar en release para repetir el ensayo aislado. Validado en macOS. Falta validar la restauración cruzada con Windows y Linux.
