# Git en Legion

D-021.2 conecta Git al host y la CLI de macOS. La pestaña visual llegará con el cliente común. Funciona sin modelos.

## Probarlo en zsh

Compila con `cargo build --workspace --locked` desde Daedalus. Usa como `PROYECTO` la raíz del repositorio y como `PERFIL` una ruta privada nueva fuera de él. Para comprobar ambas comparaciones, elige un archivo que tenga una versión preparada y otra modificación local.

```sh
target/debug/legion-host --profile "$PERFIL" \
  --issue-git "$PROYECTO" --issue-git "$PROYECTO" --issue-git "$PROYECTO"
```

El host imprime tres permisos privados de un solo uso. Cada invocación de la CLI abre una sesión. En otra terminal con las mismas variables, ejecuta cada consulta y pega un permiso distinto cuando se solicite. Sustituye README.md por la ruta relativa que quieras revisar.

```sh
cliente=(target/debug/legion --host-profile "$PERFIL" --project "$PROYECTO" git)
read -rs 'permiso?Permiso 1 ' && printf '%s\n' "$permiso" | "${cliente[@]}" status
read -rs 'permiso?Permiso 2 ' && printf '%s\n' "$permiso" | "${cliente[@]}" diff -- README.md
read -rs 'permiso?Permiso 3 ' && printf '%s\n' "$permiso" | "${cliente[@]}" diff --staged -- README.md
unset permiso
```

## Interpretar los resultados

- `status` devuelve `branch`, `head` y `changes`. Sin primer commit, `head` es nulo. Con HEAD separado, `branch` es nulo.
- Cada cambio indica la ruta y, para renombrados, el nombre original. `staged` compara HEAD con el índice. `worktree` compara el índice con la copia local. Un valor nulo indica que esa fila no aporta cambios en ese lado. Una misma ruta puede aparecer en las dos listas, incluso en filas distintas si se eliminó del índice y se volvió a crear.
- `diff` devuelve el lado, un parche unificado y la marca `binary`. Solo acepta rutas presentes en el lado solicitado. Para un archivo nuevo sin seguimiento se compara con el archivo vacío. Un binario o parche sin UTF-8 válido devuelve `binary=true` y un parche vacío.
- Una sesión de protocolo puede hacer varias consultas. Cada respuesta larga incluye un cursor `next` para continuar la misma operación en la misma conexión. El host conserva una sola consulta paginada por sesión. Iniciar otra descarta la anterior. La CLI une las páginas automáticamente.

## Alcance

El permiso de lectura permite consultar contenido modificado, incluidos archivos nuevos sin seguimiento. Concédelo solo para repositorios de confianza. Es independiente del explorador, la edición, la aprobación de propuestas y la publicación. El host lanza Git con argumentos fijos, rutas literales y bloqueos opcionales desactivados. Desactiva los hooks, el monitor externo, los conversores de texto, los programas externos de diferencias y el acceso a transportes Git.

Se admiten nombres UTF-8 y repositorios con un directorio `.git` o un worktree con referencias recíprocas verificadas. Se rechazan las inclusiones locales de configuración y `core.worktree` explícito con `git_config_unsupported`. Otros filtros locales distintos de LFS siguen bloqueados.

**Git LFS.** El estado y las diferencias ordinarias se calculan con los filtros LFS desactivados. Un archivo descargado puede aparecer como modificado frente al puntero del índice. Las diferencias, la preparación y el descarte de archivos filtrados requieren Git en la terminal (`git_filtered_path`). También se comprueban los archivos seleccionados y el contexto al iniciar un ciclo desde el host. La lectura ignora la configuración global. Antes de preparar o descartar se consultan también los atributos del usuario. Los commits y la publicación conservan la identidad, firma y hooks del usuario.

Para los archivos nuevos se admiten archivos regulares sin enlaces adicionales. Cada proceso Git de lectura tiene un máximo de 10 segundos y 2 MiB de salida. Si se supera, se devuelve `git_limit` sin mostrar una comparación parcial.

## Pruebas

```sh
cargo test --locked -p legion-host --test contracts -- git:: --ignored --test-threads=1
```

Los casos usan repositorios temporales. Comprueban aislamiento, permisos, índice intacto, primera confirmación, HEAD separado, archivos nuevos y binarios, renombrados, eliminaciones, nombres especiales, paginación y cambios externos.

<a id="d-0213"></a>
## D-021.3 · Operaciones con revisión previa

Cada comando de la tabla solicita una revisión al host. Para ejecutar, repite el comando con `--confirm` y el valor de `review.confirmation`. Entrega el permiso correspondiente por la entrada estándar. La huella identifica lo revisado y el permiso autoriza un intento. Los permisos de aprobación de parches y de edición de archivos son independientes.

| Comando tras `legion --host-profile "$PERFIL" --project "$PROYECTO" git` | Permiso de ejecución | Alcance |
|---|---|---|
| `stage -- RUTA` | `--issue-stage` | Prepara una ruta concreta, incluida la eliminación de un archivo. Para confirmar, coloca `--confirm HUELLA` antes de `--`. |
| `unstage -- RUTA` | `--issue-unstage` | Retira del índice el cambio seleccionado. En un renombrado usa el nombre nuevo y revisa ambos nombres. Conserva la copia de trabajo. |
| `commit -m "Mensaje"` | `--issue-commit` | Crea un commit local a partir de una copia verificada del índice. Respeta los hooks y la configuración de firma. Autoriza esta acción solo si confías en los hooks y en la configuración local. Un hook puede modificar el índice privado durante el commit. |
| `publish` | `--issue-publish` | Envía el commit revisado a la misma rama de origin. No fuerza el envío ni publica etiquetas adicionales. |

### Ejemplo en zsh

Desde la raíz de Daedalus, arranca un perfil nuevo con un permiso de lectura y uno para preparar un archivo. Usa una carpeta de prueba con un README.md modificado.

```sh
target/debug/legion-host --profile "$PERFIL" --issue-git "$PROYECTO" --issue-stage "$PROYECTO"
```

En otra terminal, con las mismas variables, pega el primer permiso al solicitar la revisión. Comprueba el proyecto, la rama, HEAD y las rutas. Si decides continuar, copia la huella y usa el segundo permiso.

```sh
cliente=(target/debug/legion --host-profile "$PERFIL" --project "$PROYECTO" git)
read -rs 'permiso?Permiso de lectura ' && printf '%s\n' "$permiso" | "${cliente[@]}" stage -- README.md
read -r 'huella?Valor de review.confirmation '
read -rs 'permiso?Permiso para preparar ' && printf '%s\n' "$permiso" | "${cliente[@]}" stage --confirm "$huella" -- README.md
unset permiso huella
```

El host emite permisos por grupos en este orden para Git, lectura, preparar, retirar, commit y publicación. La CLI abre una sesión por comando. Un cliente persistente puede revisar y confirmar en la misma sesión autorizada. Mantén los permisos privados.

### Garantías y límites

- La huella incluye el UUID del proyecto, rama, HEAD, entradas del índice y la operación. También incluye el contenido seleccionado al preparar, el mensaje al confirmar o el destino al publicar. Comprueba los diffs antes de autorizar. Una edición local posterior que no se prepare queda fuera del commit.
- El host serializa sus escrituras Git por proyecto. Otros procesos pueden modificar el repositorio. La comprobación previa y la operación Git no forman una transacción con editores externos. Los hooks de un repositorio de confianza pueden ejecutar código y modificar archivos. Concede permisos de escritura solo en proyectos de confianza.
- Se rechazan HEAD separado, conflictos pendientes, operaciones de integración incompletas e índices bloqueados. Se mantienen los límites de la consulta Git. El mensaje admite hasta 4096 bytes y la revisión debe caber en una trama.
- La publicación requiere un único destino origin con ruta local absoluta, HTTPS sin credenciales en la URL o SSH con usuario git. No hay autenticación interactiva en la terminal de Legion. Las pruebas usan un remoto local. La autenticación de red queda pendiente de verificación.
- Si aparece `git_index_locked`, espera a que termine el otro proceso Git. Legion conserva `.git/index.lock`. Si hay una integración en curso, por ejemplo una fusión pendiente, puede aparecer `task_conflict`. Resuelve primero la operación en curso.
- La confirmación vuelve a calcular la revisión. Si falla ese paso, el cliente recibe la causa. Si la huella calculada difiere de la revisada, recibe `patch_conflict`. En ambos casos vuelve a revisar y solicita un permiso nuevo. Ante `git_rejected`, comprueba los hooks y el estado del repositorio. Los errores identificables de firma e identidad se indican por separado. Tras 90 segundos o un resultado incierto, verifica el estado local y remoto antes de cualquier nuevo intento. El host no reintenta automáticamente.

Para ejecutar las pruebas con repositorios de usar y tirar y sin una cuenta de GitHub, usa `cargo test --locked -p legion-host --test contracts -- git::writes --ignored --test-threads=1`.
