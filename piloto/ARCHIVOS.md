# Archivos locales de Legion

D-021.1 cubre el host y la CLI en macOS. La interfaz común usará los mismos mensajes. Abrir un hilo de chat no solicita acceso a archivos.

## Probar el recorrido

Compila con `cargo build --workspace --locked`. Usa un proyecto de prueba con un README.md y un perfil privado nuevo fuera del proyecto. En una terminal, arranca el host con tres permisos para esa raíz.

```sh
target/debug/legion-host --profile "$PERFIL" \
  --issue-files "$PROYECTO" --issue-files "$PROYECTO" --issue-edit "$PROYECTO"
```

El host imprime primero los dos permisos de lectura y después el de edición. Son privados. Cada uno sirve para negociar una sesión. El cliente nativo podrá reutilizar la conexión. La CLI abre una por comando. En otra terminal con las mismas variables, ejecuta cada comando por separado. En macOS con zsh, pega el permiso correspondiente cuando lo pida. El último comando sustituye el texto del archivo de prueba.

```sh
cliente=(target/debug/legion --host-profile "$PERFIL" --project "$PROYECTO")
read -rs 'permiso?Primer permiso de lectura ' && printf '%s\n' "$permiso" | "${cliente[@]}" files list
read -rs 'permiso?Segundo permiso de lectura ' && printf '%s\n' "$permiso" | "${cliente[@]}" files read README.md
read -r 'revision?Valor de revision del documento sin comillas '
read -rs 'permiso?Permiso de edición ' && printf '%s\n%s\n' "$permiso" 'Texto de prueba' | "${cliente[@]}" files save README.md --revision "$revision"
unset permiso
```

## Contrato y límites

- `files` permite listar y leer. Guardar requiere además `file_write`. El permiso de edición abarca los textos compatibles de la raíz, incluidos archivos ocultos. No concede permisos de Git, terminal, aprobación o publicación.
- `files list [carpeta]` devuelve hasta 64 entradas por página. Si `more` es verdadero, pasa el último nombre a `--after`. El listado se vuelve a calcular en cada petición.
- Solo se admiten rutas relativas a la raíz concedida. Se rechazan enlaces simbólicos, archivos con varios enlaces físicos, rutas con `..` y componentes `.git`. La apertura externa y revelar en el sistema corresponden al cliente.
- Con [paginación IPC](IPC.md#paginas-ipc) se admiten hasta 128 KiB de texto UTF-8 sin bytes nulos, medidos antes de los escapes JSON. El host comprueba un byte adicional para detectar excesos sin recortar el documento. Una ruta larga también cuenta al medir el mensaje. Los clientes anteriores conservan el límite de una trama de 16 KiB. Solo se editan archivos existentes.
- La revisión incluye UUID del proyecto, ruta y contenido. Ante `patch_conflict`, conserva el borrador y vuelve a leer antes de decidir. El host serializa sus guardados, escribe un temporal en la misma carpeta, comprueba de nuevo el archivo y lo sustituye mediante renombrado atómico. Un proceso externo podría escribir entre la última comprobación y el renombrado. Se sincronizan el archivo y el directorio. Si falla la sincronización posterior al renombrado, el host devuelve `operation_uncertain`. Vuelve a leer antes de intentar guardar otra vez. Se conservan los bits de permisos ordinarios. No se garantiza conservar ACL, atributos extendidos o propietario.
- Los permisos de sesión y el contenido de los archivos se usan localmente. La prueba no requiere ningún proveedor.

## Pruebas de contrato

```sh
cargo test --locked -p legion-host --test contracts -- files:: --ignored --test-threads=1
```

Las pruebas usan perfiles y repositorios temporales. Cubren dos README con el mismo contenido, conflicto externo, índice Git, permisos, sustitución de raíz, paginación y entradas no admitidas. La aceptación visual de D-007 y D-008 queda pendiente.


La apertura externa admite archivos sin extensión y una lista de extensiones de documentos, imágenes y código en `workspace/desktop.rs`. El host rechaza archivos ejecutables y extensiones desconocidas. Para el resto se puede usar el permiso independiente de revelar en carpeta. La aplicación asociada por el sistema sigue formando parte de la decisión de confianza.
