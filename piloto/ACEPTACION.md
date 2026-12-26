# D-021.6 · Aceptación del motor en macOS

Desde la raíz del proyecto, con Rust, Git, Bash, `/usr/bin/sandbox-exec` y `/usr/bin/nc` disponibles, ejecuta

```sh
cargo build --workspace --locked
cargo test -p legion-host --locked --test contracts -- tools_acceptance:: --ignored --test-threads=1
```

La primera orden prepara los dos binarios que usa el contrato. La prueba necesita una PTY, un socket Unix y un puerto TCP efímero en loopback. Cabra simula el proveedor sin cuentas ni credenciales. El perfil y los repositorios son temporales.

## Recorrido

1. Abrir dos proyectos con archivos del mismo nombre, ramas distintas y borradores propios. Crear un objetivo en cada uno con la misma clave de idempotencia. Comprobar que los permisos de escritura, Git y terminal quedan limitados a la raíz autorizada.
2. Rechazar una escritura sobre una revisión obsoleta. Volver a leer, guardar y distinguir el índice de Git del árbol de trabajo. Desconectar un cliente mientras la terminal del otro proyecto sigue respondiendo. Denegar Computer Use y comprobar que el simulador registra cero pasos.
3. Interrumpir el host con SIGKILL durante una respuesta. Reiniciar sobre el mismo perfil, recuperar los borradores y objetivos, rechazar la credencial antigua y comprobar que reenviar la petición original no repite el trabajo. Completar una nueva respuesta.

## Qué observa la prueba

El host y la CLI arrancan con el entorno limpio y una regla de macOS que termina el proceso que intenta una salida IP prohibida. Antes de empezar, una conexión de control con `nc` debe terminar por SIGKILL. Tras la caída se permite únicamente el puerto del receptor local configurado como proxy. Una segunda conexión de control debe llegar a ese receptor. La prueba la retira y comprueba que el receptor sigue vacío un segundo después de terminar la nueva respuesta.

Con el host detenido en ambos puntos se revisan las entradas de primer nivel del perfil y las tablas de SQLite en modo de solo lectura. Si cambia el inventario hay que revisar el nuevo almacenamiento antes de actualizar la lista. El historial de Bash pertenece al perfil temporal.

La cobertura se limita a este recorrido y a esa ventana de observación. El inventario detecta archivos o tablas adicionales, no el contenido de cada fila ni envíos diferidos fuera de la prueba. Quedan por validar los destinos de proveedores reales y los flujos visuales de D-007 y D-008 en el cliente común.
