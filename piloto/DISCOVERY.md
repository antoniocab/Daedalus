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

El ensayo de aceptación usa ejecutables de agentes simulados y verificadores reales. Trabaja en copias temporales. Introduce errores en dos lenguajes y comprueba el rechazo de pruebas vacías. También verifica la llegada a revisión humana sin modificar las fuentes de partida.

El modo manual comprueba primero si el comando está permitido. Un nombre inventado produce `Comando no permitido`. Solo después se comprueba la instalación de un ejecutable autorizado. Si falta, se obtiene `Herramienta ausente · <nombre>`. El piloto usa `discover` para elegir una herramienta opcional ausente sin ejecutarla y confirma el diagnóstico con `verify`. Si todas las candidatas están instaladas, el piloto avisa de que falta esa condición de prueba.

## Elegir el modo

- **Automático** (`auto`, predeterminado). Inspecciona manifiestos. `discover` imprime el plan y sus problemas sin ejecutar los verificadores. `verify` exige confirmación de pruebas superadas en cada componente del plan. Si un comando falla, se detiene.
- **Manual** (`manual`). Lee [la configuración de ejemplo](d014/.daedalus/legion.json). Cada entrada de `commands` contiene el ejecutable seguido de sus argumentos. Las rutas de trabajo proceden del manifiesto detectado. El ejecutable debe pertenecer a la lista de herramientas de `legion-runtime/src/cycle/discovery.rs`. Legion pasa cada argumento por separado. Los intérpretes y gestores de paquetes sí pueden ejecutar scripts. Revisa la configuración y los scripts del proyecto antes de ejecutar código ajeno. Un componente sin configuración o sin un resumen de pruebas reconocido impide validar el conjunto.
- **Asistido** (`assisted`). Conserva el plan automático y ofrece al asesor índices de comprobaciones opcionales. Se envían tecnologías y descripciones de comprobaciones, sin código ni rutas. Solo se aceptan índices únicos del catálogo. La lista vacía conserva el plan. El asesor no instala paquetes, no proporciona comandos libres y no puede retirar pruebas. Tanto `discover` como `verify` en este modo pueden consumir cuota. En un ciclo de equipo se puede reutilizar el coordinador OpenCode si se omite `--advisor`.

Para consultar realmente a OpenCode Go se necesita una sesión activa y cuota.

```sh
./target/release/legion --project piloto/d014 verify --verification assisted --advisor opencode-go/deepseek-v4.1-flash-fast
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

El laboratorio de macOS usa una copia filtrada de texto, sin red, con fuentes de solo lectura y caché temporal. Admite hasta 2048 archivos y 16 MiB. No copia node_modules, entornos virtuales, vendor ni carpetas ocultas salvo la configuración indicada. No descarga dependencias. Los proyectos que precisen recursos externos, archivos adicionales, herramientas fuera del PATH aislado o escritura sobre las fuentes pueden fallar. TypeScript requiere herramientas compatibles ya disponibles. Los recuentos se extraen de los formatos de salida admitidos. Un resumen desconocido nunca constituye evidencia de éxito por sí solo.

El asesor actual selecciona comprobaciones adicionales para tecnologías compatibles. La lectura de README y CI y la propuesta de verificadores para lenguajes desconocidos quedan pendientes.
