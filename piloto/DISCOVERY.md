# D-014 · Project Discovery

Desde la raíz de Daedalus, con el binario compilado y macOS. El piloto [d014](d014) calcula importes en Rust, prepara una respuesta Python y formatea céntimos en JavaScript. Son tres suites independientes. Las relaciones declaradas sirven para seleccionar pruebas. Este piloto no inicia un servidor ni prueba el transporte entre servicios.

```sh
bin=./target/release/legion
$bin --project piloto/d014 discover
$bin --project piloto/d014 verify
$bin --project piloto/d014 verify --verification manual
$bin --project piloto/d014 discover --file backend/src/total.py
python3 piloto/aceptacion_d014.py "$bin"
```

El ensayo de aceptación usa ejecutables de agentes simulados y verificadores reales. Trabaja en copias temporales. Introduce errores en Python, JavaScript y Rust. Comprueba el rechazo de suites vacías y de una suite con una omisión y un fallo esperado. En el ciclo final, el paquete Rust hereda la edición 2021 del workspace. El revisor simulado exige los recuentos de los tres componentes y el parche queda pendiente de aprobación sin modificar las fuentes de partida.

El modo manual comprueba primero si el comando está permitido. Un nombre inventado produce `Comando no permitido`. Solo después se comprueba la instalación de un ejecutable autorizado. Si falta, se obtiene `Herramienta ausente · <nombre>`. El piloto usa `discover` para elegir una herramienta opcional ausente sin ejecutarla y confirma el diagnóstico con `verify`. Si todas las candidatas están instaladas, el piloto avisa de que falta esa condición de prueba.

## Elegir el modo

- **Automático** (`auto`, predeterminado). Inspecciona manifiestos. `discover` imprime el plan y sus problemas sin ejecutar los verificadores. `verify` exige confirmación de pruebas superadas en cada componente del plan. Si un comando falla, se detiene.
- **Manual** (`manual`). Lee [la configuración de ejemplo](d014/.daedalus/legion.json). Cada entrada de `commands` contiene el ejecutable seguido de sus argumentos. Las rutas de trabajo proceden del manifiesto detectado. El ejecutable debe pertenecer a la lista de herramientas de `legion-runtime/src/cycle/discovery.rs`. Legion pasa cada argumento por separado. Los intérpretes y gestores de paquetes sí pueden ejecutar scripts. Revisa la configuración y los scripts del proyecto antes de ejecutar código ajeno. Un componente sin configuración o sin un resumen de pruebas reconocido impide validar el conjunto.
- **Asistido** (`assisted`). Conserva el plan automático y ofrece al asesor índices de comprobaciones opcionales. Se envían tecnologías y descripciones de comprobaciones, sin código ni rutas. Solo se aceptan índices únicos del catálogo. La lista vacía conserva el plan. El asesor no instala paquetes, no proporciona comandos libres y no puede retirar pruebas. Tanto `discover` como `verify` en este modo pueden consumir cuota. En un ciclo de equipo se puede reutilizar el coordinador OpenCode si se omite `--advisor`.

Para consultar realmente a OpenCode Go se necesita una sesión activa y cuota.

```sh
./target/release/legion --project piloto/d014 verify --verification assisted --advisor opencode-go/deepseek-v4.1-flash-fast
```

<a id="evidencia"></a>
## D-024.22 · Cómo leer la evidencia

En cada componente, `discover` devuelve `commands` con los argumentos locales y `checks` con la clasificación en el mismo orden. La primera posición corresponde al comando `#1`. Revisa `warnings` para conocer las limitaciones de alcance y `problems` para saber qué impide ejecutar el plan.

| Valor de `checks` | Cómo lo interpreta Legion |
|---|---|
| `cargo_test`, `unittest`, `pytest`, `node_test`, `go_test` | El comando debe terminar bien y producir un resumen con al menos una prueba superada. |
| `auxiliary` | Comprobación de compilación, formato, sintaxis o análisis. Debe terminar bien y aporta cero pruebas al recuento. |
| `unknown` | El verificador desconoce el alcance del comando para ese componente. En modo manual emite un aviso. Si se ejecuta, su fallo detiene la verificación y su éxito aporta cero pruebas. |

Por ejemplo, en el plan manual de `node:frontend`, `#1 node · auxiliar, #2 node=2` indica que el primer comando comprobó la sintaxis y el segundo superó dos pruebas. Los números de comando vuelven a empezar en cada componente. El resumen que recibe el revisor incluye índices, herramientas y recuentos. Los argumentos completos quedan en el plan local. El total suma ejecuciones y puede incluir la misma prueba en dos comandos. Tampoco garantiza que se hayan ejercitado todas las líneas modificadas.

El modo manual exige al menos un comando de pruebas reconocido por componente antes de ejecutar el plan. Si un comando propio envuelve las pruebas en un script genérico, declara también una invocación directa del verificador. Los modos automático y asistido mantienen las pruebas obligatorias.

Para `unittest`, Legion resta del total de `Ran` las omisiones y los fallos esperados del resumen final. Por ejemplo, cuatro pruebas con una omitida y un fallo esperado acreditan dos éxitos. Si no queda ninguna o el resumen es ambiguo, el componente queda sin verificar.

### Edición de Rust

Antes de editar, el ciclo obtiene la edición efectiva de cada paquete con `cargo metadata --format-version 1 --offline --locked --no-deps` en la copia aislada. Respeta `edition.workspace = true` y las ediciones explícitas de otros miembros. Para cada archivo modificado, `rustfmt` recibe la edición del paquete que lo contiene. Si Legion no puede resolver el paquete de una fuente Rust editable, detiene el ciclo antes de pedir la implementación.

Para repetir la prueba con un paquete que hereda Rust 2021 y otro que declara 2024, ejecuta desde la raíz en macOS.

```sh
cargo test --locked -p legion-runtime --lib -- --ignored rustfmt_uses_the_package_edition_across_labs
```

## Componentes y alcance

La clave combina tecnología y ruta relativa, por ejemplo `rust:.` para la raíz. Sin filtros se incluyen todos los componentes detectados, incluso pilotos independientes. Con `--file` se selecciona el componente más cercano del lenguaje correspondiente y sus dependientes transitivos declarados en `depends`. Se puede repetir el filtro. En `cycle run` se utilizan las fuentes editables, con las mismas opciones de verificación. Legion conserva el plan durante los intentos y registra componentes y herramientas en el grafo del ciclo. Una ejecución nueva redescubre el proyecto. El archivo de configuración forma parte de la huella de aprobación.

D-014 declara que el frontend depende del backend y el backend del núcleo. Un cambio en JavaScript activa una suite, un cambio en Python activa dos y un cambio en Rust activa tres. Declara estas relaciones en proyectos reales, pues Legion aún no infiere dependencias entre lenguajes por imports.

| Tecnología | Detección | Verificación automática |
|---|---|---|
| Rust | Cargo.toml y Cargo.lock | Build, test, Clippy y formato |
| Python | pyproject.toml, requirements.txt, setup.py, setup.cfg | unittest o pytest según configuración e imports |
| Node | package.json | node --test o script npm test, build y lint si existen |
| Go | go.mod | go test y go vet. Pendiente de prueba real con Go instalado |
| Java/Gradle, Swift, .NET, CMake y PHP | Manifiestos habituales | Solo detección. Bloquean la verificación automática |

## Límites de esta versión

El laboratorio de macOS usa una copia filtrada de texto, sin red, con fuentes de solo lectura y caché temporal. Admite hasta 2048 archivos y 16 MiB. No copia `node_modules`, entornos virtuales, vendor ni carpetas ocultas salvo la configuración indicada. No descarga dependencias. Los proyectos que precisen recursos externos, archivos adicionales, herramientas fuera del PATH aislado o escritura sobre las fuentes pueden fallar. TypeScript requiere herramientas compatibles ya disponibles. Los recuentos se extraen de los formatos de salida admitidos. Un resumen desconocido nunca constituye evidencia de éxito por sí solo.

El asesor actual selecciona comprobaciones adicionales para tecnologías compatibles. La lectura de README y CI y la propuesta de verificadores para lenguajes desconocidos quedan pendientes.

## M4.6.C · Dependencias y objetivos

Para Node con dependencias directas o de desarrollo prepara la instalación local con npm antes de iniciar el objetivo. Legion compara el manifiesto con `package-lock.json` y el índice `node_modules/.package-lock.json`. Comprueba versiones e integridad declarada, sin recalcular el contenido de cada paquete. Solo da lectura a las dependencias del componente. Rechaza dependencias directas enlazadas o ausentes. No instala paquetes ni comparte la caché de escritura. Detecta TypeScript declarado junto a `tsconfig.json` aunque no exista un script llamado `check`.

La instantánea omite y cuenta los enlaces ajenos a las fuentes y configuración admitidas. No recorre directorios enlazados. Rechaza enlaces que sustituyan una fuente o un manifiesto. Las rutas pueden incluir espacios, corchetes, paréntesis, `@` y `+`. Los límites por selección son 32 archivos y 128 KiB. No se autorizan cambios en manifiestos, scripts de configuración ni documentos arbitrarios.

En `/goal --verification manual` se exige una prueba reconocible por componente en `.daedalus/legion.json`. Con `--verification assisted` el coordinador elige índices de comprobaciones opcionales durante el propio reparto. No se admite un asesor separado en el objetivo. La selección queda en el plan y se valida también al reanudar. Las pruebas obligatorias siguen activas. Si no existen opciones adicionales se informa antes de llamar al modelo.

Para medir Cargo ejecuta `cargo test -p legion-runtime --locked --offline rust_workspace_with_cached_dependencies -- --ignored --nocapture` en macOS. Compara dos compilaciones dentro de un mismo laboratorio y comprueba que un segundo laboratorio comienza sin artefactos. Cada intento nuevo sigue usando un directorio privado.

## M4.6.D · Evidencia de pytest

Solo se cuentan pruebas aprobadas en la última línea no vacía de la salida estándar de pytest. Por ejemplo, `2 passed, 1 skipped in 0.05s` acredita dos. Los mensajes previos, las advertencias de stderr y las omisiones no añaden aprobados. Si falta el resumen, es ambiguo o aparece texto después, el resultado no acredita pruebas.
