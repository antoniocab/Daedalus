# Terminal del usuario en Legion

D-021.4 incorpora una PTY al host local y un cliente interactivo de diagnóstico en macOS. El [panel de escritorio de M3.5](../apps/desktop/README.md#terminal) utiliza los mismos mensajes sobre la conexión del controlador. El permiso de cada operación se libera con `release_permission`. La revocación completa sigue cerrando todas sus sesiones. Una interfaz de texto para manejar Daedalus entero desde la consola queda como propuesta posterior.

## Probar en macOS

Compila con `cargo build --workspace --locked`. Usa un proyecto de confianza y un perfil privado nuevo fuera del proyecto. En ambas ventanas de zsh define las mismas rutas absolutas en `PROYECTO` y `PERFIL`. Desde la raíz de Daedalus inicia el host en la primera ventana.

```sh
target/debug/legion-host --profile "$PERFIL" --issue-terminal "$PROYECTO"
```

El host imprime un permiso privado. En la segunda ventana usa el siguiente bloque y pega el permiso cuando se solicite.

```sh
read -rs 'permiso?Permiso de terminal '
printf '%s\n' "$permiso" | target/debug/legion --host-profile "$PERFIL" \
  --project "$PROYECTO" terminal --shell /bin/zsh
unset permiso
```

Comprueba la ruta con `pwd` y el tamaño con `stty size`. Cambia el tamaño de la ventana y repite. Prueba `sleep 30` y pulsa Ctrl+C. Usa `jobs` para gestionar trabajos de la shell. Escribe `exit` para salir o pulsa Ctrl+] para cerrar la sesión. La CLI requiere una terminal de control y lee las teclas desde `/dev/tty`. La entrada estándar solo transporta el permiso.

## Permisos y alcance

- Cada permiso admite una conexión y una sola apertura. Para dos proyectos inicia el host con dos opciones `--issue-terminal`, cada una con su raíz. Usa una conexión independiente para cada terminal.
- **Una shell puede ejecutar cualquier comando permitido por tu cuenta**, incluidos comandos Git y accesos fuera del proyecto. La ruta de inicio y los identificadores protegen el enrutamiento entre terminales. No constituyen un entorno aislado. Nunca entregues este permiso a modelos ni a clientes sin confianza.
- Se acepta una ruta absoluta registrada en `/etc/shells` o `/bin/sh`. Por defecto se usa `SHELL` y, si falta, `/bin/sh`. Los archivos de inicio de la shell pueden cambiar el directorio, cargar credenciales o guardar historial. Legion transmite un conjunto limitado de variables y no guarda el contenido de la PTY en SQLite.
- El host informa de la raíz y de la rama inicial si puede leerla en `.git/HEAD`. Tras un cambio de rama o un `cd`, estos datos iniciales pueden quedar desactualizados. Queda pendiente la selección de una copia de tarea desde la interfaz.

## Contrato del cliente

| Operación | Comportamiento |
|---|---|
| `open` | Abre la shell con filas y columnas entre 1 y 1000. Devuelve UUID de terminal, proyecto, PID y datos iniciales. |
| `read` | Entrega hasta 8192 bytes en base64 y, tras drenar la salida, el código de terminación. Una lectura vacía sin código indica que hay que seguir leyendo. |
| `write` | Admite de 1 a 8192 bytes por mensaje. La entrada pendiente está limitada a 32 KiB. Ante `terminal_busy`, sigue leyendo antes de enviar el bloque rechazado. |
| `resize` e `interrupt` | Cambian el tamaño o envían el carácter Ctrl+C. Su interpretación depende de la aplicación activa. |
| `processes` y `stop_job` | Muestran hasta 128 procesos con PID, grupo y estado de primer plano. El host valida la pertenencia a la sesión antes de enviar SIGTERM a un grupo distinto de la shell. |
| `close` | Señaliza los trabajos asociados, libera la PTY y espera a la shell. La desconexión también cierra la terminal. Los procesos que se separen deliberadamente de la sesión pueden sobrevivir. |

Mantén la conexión abierta mientras el panel esté oculto. Continúa leyendo y acota el historial visible. Cuando el cliente deja de leer, el búfer del sistema puede frenar al proceso. El cliente debe interpretar secuencias de terminal y UTF-8 de forma incremental, sin ejecutar automáticamente acciones de escritorio.

## Pruebas

```sh
cargo test --locked -p legion-host --test contracts -- terminal:: --ignored --test-threads=1
```

Las pruebas usan dos carpetas temporales, shells locales y procesos de corta duración. Comprueban aislamiento, permisos, tamaño, interrupción, control de trabajos, desconexión y 200.000 bytes de salida binaria. La implementación actual usa el transporte Unix. Faltan la validación en Linux y la conexión de ConPTY en Windows.
