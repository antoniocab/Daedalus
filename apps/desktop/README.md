# Daedalus · M3.2

Primera ventana de desarrollo para macOS arm64. La vista común se compila con React, TypeScript y esbuild. AppKit presenta la ventana, los menús y el selector de carpetas. WKWebView carga los recursos del paquete desde disco. El puente de [macOS](../macos/Daedalus/Bridge.swift) solo admite acciones concretas sobre proyectos abiertos desde el selector. Legion mantiene el catálogo en un proceso local independiente.

## Compilar y abrir

Desde la raíz, con Node, npm, Rust, las herramientas de Apple y las dependencias de Cargo en caché, ejecuta lo siguiente.

```sh
npm ci --prefix apps/desktop --ignore-scripts --no-audit --no-fund
sh apps/macos/Daedalus/build.sh
open target/Daedalus.app
```

La firma es local. Cierra la aplicación antes de recompilar. El perfil de escritorio se guarda en `~/Library/Application Support/Daedalus/desktop`. Está separado del perfil habitual de la CLI. Elige la misma carpeta para recuperar sus conversaciones en ese perfil. Al reiniciar, la app restaura las pestañas en orden, el proyecto activo y el hilo elegido. El fichero privado `tabs.json` contiene rutas canónicas e identificadores. Los borradores siguen en Legion. Si falta un proyecto o cambia de identidad, se omite con aviso. Cerrar una pestaña la retira del próximo inicio.

- **⌘O** abre una carpeta. El botón + añade otra pestaña. **⌘N** crea un chat en el proyecto activo.
- **Intro** envía y **Mayús Intro** inserta un salto. Cabra repite el mensaje para ensayar el flujo sin gastar cuota. La vista recupera hasta 500 eventos recientes por hilo al abrirlo.
- Los proveedores externos requieren su CLI o API configurada y el identificador de modelo. El botón **Historial** permite elegir hasta 20 turnos completos del hilo. Legion los ordena cronológicamente y comprueba que caben en 16 KiB de contexto. La búsqueda se limita a los últimos 512 eventos y 64 KiB de registros, hasta el último borrado o compactación. Si un turno queda fuera, se rechaza la selección completa. La confirmación nativa muestra el contenido exacto que prepara Legion. Cancelar conserva el borrador. El historial empieza vacío y la selección se borra al enviar, cambiar de modelo o hilo y reiniciar. Un borrador con adjuntos se conserva para revisarlo desde la CLI. Las aplicaciones iniciadas desde Finder pueden tener un PATH distinto al de tu terminal.
- **Archivos** y **Git** permiten consulta. Para volver al chat usa Esc. El cliente reúne las páginas IPC del documento completo y muestra hasta 8192 puntos de código por página. Se mantiene el límite de Legion de 128 KiB por documento UTF-8. La edición y las operaciones de escritura de Git siguen pendientes.

## Prueba aislada

```sh
sh apps/macos/Daedalus/test.sh
sh apps/macos/Diagnostic/build.sh
python3 piloto/aceptacion_d017.py
```

La primera prueba ejecuta la interfaz empaquetada. Crea dos repositorios y un perfil temporales, lee un archivo y su diferencia de Git, envía un turno a Cabra y comprueba el historial y el borrador tras cerrar y reabrir la pestaña. También recorre cinco páginas de un documento de 128 KiB, verifica la vista previa y cancela el envío externo. Dos nuevos arranques comprueban los borradores de ambos proyectos y la ausencia de una carpeta. El diagnóstico comprueba por separado la reconexión del cliente Swift compartido.
