# Razonamiento proposicional verificable (v1)

El motor Rust del host enumera todos los mundos booleanos compatibles con
las premisas explícitas (hasta 12 átomos, 4.096 mundos, 96 nodos). Distingue
deducción, refutación, indeterminación y contradicción sin deducir cualquier
conclusión de premisas inconsistentes. Devuelve un contraejemplo concreto
cuando existe. No es un modelo neuronal, no ejecuta código y no usa GPU.

Ejemplos directamente en la aplicación:

- /logica si "llueve" entonces "suelo mojado"; "suelo mojado"; ¿"llueve"?
- /logica "puerta abierta" y no "puerta abierta"; ¿"luz encendida"?
- /logic if "sensor" then "light"; not "light"; ?not "sensor"

Las comillas delimitan proposiciones exactas, los puntos y coma separan
premisas; ¿ o ? inicia la conclusión. Use paréntesis para desambiguar.
Operadores y/and, o/or, xor, no/not, si/if entonces/then, si y solo si/iff.
El alias /logica-json admite un AST JSON explícito y acotado.

Pruebas: ocho trampas clásicas, 40 combinaciones de operadores con
oráculo por tabla de verdad, seis ejemplos de notación bilingüe, rechazo de
entradas malformadas, discrepancia entre formalizaciones y límites. CLI
real: 6/6 casos controlados, cinco respuestas y una abstención esperada
(evals/formal-logic-controlled-v1.json).

## Lenguaje natural no controlado: experimental
Se pide a Qwen una formalización y una segunda con el mismo mapa de
átomos. El host exige equivalencia de premisas y conclusión en todos
los mundos, no solo igualdad de veredicto. La prueba solo es válida para
la formalización; no certifica su significado natural. No se debe hacer
pasar la segunda llamada al mismo modelo por verificación independiente.
Las respuestas naturales se marcan explícitamente como hipótesis.

- v1: 0/8 veredictos coincidentes, ocho abstenciones.
- v2 (ejemplos de formato): 5/14 veredictos coincidentes, ocho abstenciones,
  un veredicto equivocado. Nuevos seis casos: 2/6 coincidentes.
- Además, en un caso coincidente (Ada/reporte) la formalización confundió
  la ausencia del reporte con la negación de un átomo distinto. En otro,
  el modelo convirtió "interruptor apagado" y "encendido" en dos átomos
  independientes: no detectó la contradicción. Por tanto, ni siquiera
  5/14 equivale a cinco traducciones semánticamente correctas.

Evidencia: evals/formal-logic-natural-v1.json y
evals/formal-logic-natural-v2.json (salida de las versiones de prueba,
antes de agregar advertencia reforzada). No promover este traductor a
verificador de lenguaje natural. Siguientes pasos: mejorar traducción
semántica con supervisión de premisas y contraejemplos, más problemas
inéditos, y pruebas de transferencia. No inflar parámetros para
reemplazar la verificación.