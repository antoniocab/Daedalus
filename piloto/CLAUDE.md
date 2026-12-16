# D-001 · Comparación de perfiles de Claude Code

Pruebas del 16 de diciembre de 2026 con Claude Code 2.1.347 en macOS. Una ejecución por perfil. Los tiempos se midieron entre el alta y el paso a revisión en SQLite e incluyen las pruebas de Node y la generación del diff.

| Modelos observados | Esfuerzo solicitado | Herramienta Agent | Duración | Node |
|---|---|---|---|---|
| claude-opus-5-5 → claude-sonnet-5-5 | high → medium | Una llamada a legion-executor | 6,822 s | 1/2 → 2/2 |
| claude-sonnet-5-5 | low | Ninguna | 1,724 s | 1/2 → 2/2 |

Ambos propusieron `String(resto).padStart(2, '0')`. El piloto pedía una expresión con padStart y validó los argumentos antes de ejecutarla en una copia temporal. El archivo original conserva el fallo.

En la ejecución conjunta, Legion enlazó la llamada de Opus con el mensaje de Sonnet mediante el identificador de herramienta. Verificó que la expresión del ejecutor coincidiera con la respuesta final. En la individual, Legion exigió que el único modelo observado fuera el seleccionado y que no hubiese delegación.

Los eventos identifican los modelos. Los niveles reflejan la configuración solicitada. No se midieron el esfuerzo interno ni el coste. La diferencia de tiempo en este ejercicio acotado no permite estimar el rendimiento en tareas más grandes.
