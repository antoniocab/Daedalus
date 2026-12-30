# Daedalus · M3.1

Primera ventana de desarrollo para macOS arm64. La vista común se compila con React, TypeScript y esbuild. AppKit presenta la ventana, los menús y el selector de carpetas. WKWebView carga los recursos del paquete desde disco. El puente de [macOS](../macos/Daedalus/Bridge.swift) solo admite acciones concretas sobre proyectos abiertos desde el selector. Legion mantiene el catálogo en un proceso local independiente.

## Compilar y abrir

Desde la raíz, con Node, npm, Rust, las herramientas de Apple y las dependencias de Cargo en caché, ejecuta lo siguiente.

```sh
npm ci --prefix apps/desktop --ignore-scripts --no-audit --no-fund
sh apps/macos/Daedalus/build.sh
open target/Daedalus.app
```

La firma es local. Cierra la aplicación antes de recompilar. El perfil de escritorio se guarda en `~/Library/Application Support/Daedalus/desktop`. Está separado del perfil habitual de la CLI. Elige la misma carpeta para recuperar sus conversaciones en ese perfil. El usuario vuelve a abrir los proyectos al iniciar la app.

- **⌘O** abre una carpeta. El botón + añade otra pestaña. **⌘N** crea un chat en el proyecto activo.
- **Intro** envía y **Mayús Intro** inserta un salto. Cabra repite el mensaje para ensayar el flujo sin gastar cuota. La vista recupera hasta 500 eventos recientes por hilo al abrirlo.
- Los proveedores externos requieren su CLI o API configurada y el identificador de modelo. Cada envío pide confirmación nativa y solo incorpora el texto actual. Un borrador con adjuntos se conserva para revisarlo desde la CLI. Las aplicaciones iniciadas desde Finder pueden tener un PATH distinto al de tu terminal.
- **Archivos** y **Git** permiten consulta. Para volver al chat usa Esc. La lectura de documentos se limita a los que caben en la respuesta IPC sin paginar. La edición y las operaciones de escritura de Git siguen pendientes.

## Prueba aislada

```sh
/usr/bin/timeout 45 target/Daedalus.app/Contents/MacOS/Daedalus --smoke
sh apps/macos/Diagnostic/build.sh
python3 piloto/aceptacion_d017.py
```

La primera prueba ejecuta la interfaz empaquetada. Crea dos repositorios y un perfil temporales, lee un archivo y su diferencia de Git, envía un turno a Cabra y comprueba el historial y el borrador tras cerrar y reabrir la pestaña. En este modo se rechazan los envíos externos. El diagnóstico comprueba por separado la reconexión del cliente Swift compartido.
