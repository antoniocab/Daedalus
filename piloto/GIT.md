# Git de lectura en Legion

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

El permiso permite consultar contenido modificado, incluidos archivos nuevos sin seguimiento. Concédelo solo para repositorios de confianza. Es independiente del explorador, la edición, la aprobación de propuestas y la publicación. El host lanza Git con argumentos fijos, rutas literales y bloqueos opcionales desactivados. Desactiva los hooks, el monitor externo, los conversores de texto, los programas externos de diferencias y el acceso a transportes Git.

Esta versión requiere un directorio `.git` en la raíz y nombres UTF-8. Excluye submódulos y árboles enlazados con un archivo `.git`. Rechaza repositorios con filtros configurados localmente, inclusiones de configuración o `core.worktree` explícito. Para los archivos nuevos se admiten archivos regulares sin enlaces adicionales. Cada proceso Git tiene un máximo de 10 segundos y 2 MiB de salida. Si se supera, se devuelve `git_limit` sin mostrar una comparación parcial.

## Pruebas

```sh
cargo test --locked -p legion-host --test contracts -- git:: --ignored --test-threads=1
```

Los casos usan repositorios temporales. Comprueban aislamiento, permisos, índice intacto, primera confirmación, HEAD separado, archivos nuevos y binarios, renombrados, eliminaciones, nombres especiales, paginación y cambios externos.
