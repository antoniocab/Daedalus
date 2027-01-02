<p align="center"><img src="apps/desktop/mark-inline.png" width="100" alt="Daedalus"></p>
<h1 align="center">Daedalus</h1>
<p align="center">Trabaja con un agente o reparte una tarea entre varios. Elige quién planifica, quién escribe el código y quién revisa el parche. Tú decides qué se aplica.</p>

<p align="center">
  <a href="https://github.com/antoniocab/Daedalus/blob/m46/selector/PLAN.md#m46"><img alt="Legion 0.1.0-dev" src="https://img.shields.io/badge/Legion-0.1.0--dev-6554cb"></a>
  <img alt="macOS · Apple silicon" src="https://img.shields.io/badge/macOS-Apple_silicon-374151?logo=apple">
  <a href="docs/legion.es.md"><img alt="Rust" src="https://img.shields.io/badge/Rust-2024-a44522?logo=rust"></a>
  <a href="#privacidad"><img alt="Cero telemetría" src="https://img.shields.io/badge/telemetr%C3%ADa-cero-167959"></a>
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/licencia-MIT-blue"></a>
</p>

<p align="center">
  <a href="#clonar-y-compilar"><img alt="Compilar para macOS" src="https://img.shields.io/badge/Compilar_para_macOS-2563eb?style=for-the-badge&amp;logo=apple"></a>
  <a href="docs/legion.es.md"><img alt="Guía técnica de Legion" src="https://img.shields.io/badge/Legion_CLI-303846?style=for-the-badge&amp;logo=gnubash&amp;logoColor=white"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <a href="#cómo-funciona-legion">Cómo funciona</a> · <a href="https://github.com/antoniocab/Daedalus/blob/m46/selector/PLAN.md#m46">Hoja de ruta</a> · <a href="https://github.com/antoniocab/Daedalus/issues/new">Informar de un fallo</a>
</p>

<p align="center">
  <a href="docs/images/daedalus-team-es.png"><img src="docs/images/daedalus-team-es.png" width="920" alt="Selector de equipo de Daedalus con DeepSeek Flash coordinando, GPT-5.4 ejecutando y Claude Sonnet revisando una corrección de paginación"></a>
</p>
<p align="center"><sub>Vista previa de M4.6.A en la rama de desarrollo <a href="https://github.com/antoniocab/Daedalus/tree/m46/selector"><code>m46/selector</code></a> con datos de ejemplo.</sub></p>

**Versión de desarrollo para Mac con Apple Silicon.** Daedalus incluye Legion, un proceso local escrito en Rust que gestiona los proyectos, los permisos y las tareas de los agentes. La app de macOS se compila desde el código fuente. Windows y Linux están previstos. Todavía no hay una alpha pública para descargar.

## Clonar y compilar

Necesitas Git, Rust estable con Cargo, Node.js con npm y las herramientas de línea de comandos de Xcode. Estos comandos compilan la rama de las capturas. La primera descarga de dependencias requiere conexión. El script de la app ejecuta Cargo sin red.

```sh
git clone --branch m46/selector https://github.com/antoniocab/Daedalus.git
cd Daedalus
cargo fetch --locked
npm ci --prefix apps/desktop --ignore-scripts --no-audit --no-fund
sh apps/macos/Daedalus/build.sh
open target/Daedalus.app
```

El script firma la aplicación en tu Mac. Cierra Daedalus antes de volver a compilar. Si al abrirla desde Finder falta alguna CLI, cierra la app y ejecuta `./target/Daedalus.app/Contents/MacOS/Daedalus` desde la terminal donde funcione esa herramienta.

**Pruébala sin cuenta.** Abre una carpeta de confianza con **⌘O**, crea un chat con **⌘N** y elige **Ensayo local** en `/model`. Cabra te devuelve el mensaje en local. Para probar una tarea de programación con un test que falla, ejecuta el [piloto local de la CLI](docs/legion.es.md#piloto-local-sin-consumo-de-ia).

## Qué puedes hacer

| Tarea | Por dónde empezar |
| --- | --- |
| Consultar a un modelo | Elígelo con `/model`. Abre **Contexto** para incluir mensajes anteriores, archivos o decisiones del proyecto. |
| Formar un equipo | Con `/agents` eliges quién coordina, ejecuta y revisa. Puedes repetir modelo, combinar proveedores y ajustar el esfuerzo por función cuando el modelo lo admita. |
| Encargar una tarea | Con `/goal` revisas los archivos, los intentos y el presupuesto de llamadas antes de empezar. |
| Consultar disponibilidad | `/providers` muestra las herramientas detectadas. `/usage` muestra las ventanas de cuota y sus reinicios cuando se conocen. Detectar una CLI no verifica la sesión. |
| Editar y probar | Abre un archivo desde **Archivos**, guarda con **⌘S** o abre una terminal con `/terminal`. Cada proyecto tiene su pestaña. |
| Conservar decisiones | Guarda una decisión en **Memoria del proyecto** y elige qué conservar al borrar la conversación. |
| Probar Computer Use | `/clock` comprueba las dos versiones de Reloj incluidas en la app según los permisos del proyecto. [Alcance y permisos](COMPUTER_USE.md) |

## De la tarea al commit

1. **Conecta tus herramientas.** Inicia sesión en la CLI de Codex, Claude Code u OpenCode. Una sesión compatible permite coordinar el trabajo sin añadir una clave de API. También puedes usar una [API compatible con OpenAI u Ollama en local](docs/legion.es.md#api-compatible-con-ollama-local).
2. **Reparte el trabajo.** En **Equipo**, decide si el coordinador se dedica a delegar o también puede implementar cambios. Para reproducir el ejemplo de la captura, prueba `/goal Corrige los mensajes duplicados al paginar el historial y añade una prueba de regresión`. Selecciona los archivos de código y pruebas de tu proyecto.
3. **Revisa la propuesta.** Comprueba las diferencias y las pruebas que ejecutó Legion. Aprobar y aplicar son acciones separadas. Si una interrupción deja cambios inesperados, **Revisar recuperación** permite cerrar el intento conservando los archivos en disco.
4. **Elige qué incluir en el commit.** Abre `/git`, revisa cada archivo, prepara los cambios que quieras incluir y haz el commit. Publicar en la misma rama de `origin` requiere otra confirmación.

<p align="center">
  <a href="docs/images/daedalus-git-es.png"><img src="docs/images/daedalus-git-es.png" width="900" alt="Vista de Git con el cursor de dos campos en history.rs y dos archivos pendientes de preparar"></a>
</p>

## Cómo funciona Legion

Daedalus guarda la conversación y el estado del proyecto en un perfil local. Legion reparte las tareas, comprueba el parche en un entorno aislado y muestra el resultado. El diagrama distingue el flujo controlado actual, las sesiones nativas previstas y el uso experimental de herramientas por API.

<p align="center">
  <a href="docs/architecture/daedalus-legion-es.png"><img src="docs/architecture/daedalus-legion-es.png" width="610" alt="Legion coordina agentes, ejecuta pruebas y presenta el parche para aprobación humana. La ejecución controlada está disponible, las sesiones nativas están previstas y las herramientas por API son experimentales."></a>
</p>

> 🐐 Si la cabra te sirve un LLM, bienvenida al equipo.

## Cuatro principios

1. **Los modelos son reemplazables.** Cambiar de modelo o de coordinador conserva el hilo del proyecto, el trabajo pendiente y las pruebas ya realizadas.
2. **El conocimiento pertenece al usuario.** La memoria se guarda localmente por proyecto. El usuario decide qué corregir, exportar, eliminar y compartir.
3. **La infraestructura es independiente del proveedor.** Legion controla las tareas, Git, la memoria, los permisos y Computer Use. Cada proveedor se conecta mediante un adaptador.
4. **La ubicación del motor es independiente de la interfaz.** El escritorio funciona sin servidor. [Legion Server](PLAN.md#legion-server--homelab-opcional-tras-m46-y-la-primera-alpha-local) es una opción futura para desarrolladores con un nodo propio 24/7. No se requiere Docker ni K3s.

## Privacidad

**Cero telemetría.** Daedalus y Legion no envían estadísticas de uso, identificadores de instalación ni informes automáticos de fallos. Los proveedores externos reciben los mensajes y el contexto que les envías. Cada uno aplica sus propias políticas y cuotas. Revisa los adjuntos antes de compartirlos.

El perfil de escritorio se guarda en `~/Library/Application Support/Daedalus/desktop`, separado del perfil de la CLI. Las [copias cifradas](piloto/PORTABILIDAD.md) pueden incluir conversaciones, memoria y configuración. Guarda la clave aparte y ensaya la restauración. Borrar un chat local conserva las copias anteriores y el historial de los proveedores.

## Hoja de ruta

| Etapa | Alcance |
| --- | --- |
| Disponible al compilar | Aplicación para macOS, chat persistente, equipos, Git, terminal, memoria de grafos y recuperación de parches. |
| [M4.6](https://github.com/antoniocab/Daedalus/blob/m46/selector/PLAN.md#m46-estabilidad) | Mejorar el arranque, las verificaciones, el diagnóstico de fallos y los relevos. Completar un cambio de Daedalus desde la propia app. |
| Previsto | Modo de auditoría independiente `/audit`, sesiones nativas de agentes y adaptadores de escritorio para Windows y Linux. |
| Tras la alpha local | Legion Server opcional para servidores propios y clientes MCP. La sincronización híbrida llegará después. |

## Desarrollo

[Guía de la CLI de Legion](docs/legion.es.md) · [Compilación y pruebas](docs/legion.es.md#desarrollo) · [Guía de escritorio](apps/desktop/README.md) · [Plan completo](https://github.com/antoniocab/Daedalus/blob/m46/selector/PLAN.md)

Activa [Gitleaks](docs/legion.es.md#protección-de-secretos-con-gitleaks) antes del primer commit. Al [informar de un fallo](https://github.com/antoniocab/Daedalus/issues/new), incluye la revisión, la versión de macOS, los pasos para reproducirlo y el resultado esperado. Elimina las credenciales, las rutas privadas y el contenido del proyecto.

## Autor y licencia

Daedalus © 2026 [Antonio Cabrera](https://github.com/antoniocab). Distribuido bajo [licencia MIT](LICENSE).
