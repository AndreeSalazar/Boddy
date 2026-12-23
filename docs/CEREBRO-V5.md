# Cerebro v5: comprensión, composición y manejo acotado de PC

## Pesos y capacidades

El perfil nuevo conserva los checkpoints previos de 256 características
y añade 1.024 características: 767 trigrama, 256 de palabra completa y sesgo.
32 posiciones, 96 símbolos, 3.145.728 parámetros, 12 MiB f32. Es un
decodificador posicional disperso, **no Transformer ni atención**; los pesos
no nulos alcanzaron 891.552 con el corpus de 150 filas. No se infla vocabulario
ni se declara el tamaño equivalente a inteligencia general.

Resident entrenó el corpus v5 autónomamente con CUDA y paridad CPU, sin
llamadas Qwen. Se mantuvieron 36/36 controles formateados. Preguntas naturales:
generación 7/12 (antes 4/12); selección 8/12 (antes 9/12). No hay mejora
uniforme. Intenciones PC nuevas: 5/6; el caso de eliminación se clasificó
mal, por eso el host impone un contrato independiente y se abstuvo.

## Operación del escritorio

En Boddy Companion escribe, por ejemplo, "pc esta boddy estudiando ahora",
"pc cuantos recursos graficos tengo libres" o "pc quiero abrir el mapa de
super grafo". Se elige un alumno v5 con examen de controles completo, se
presenta una propuesta y solo tras pulsar Confirmar acción el host actúa.
La lista contiene estado Resident, recursos GPU, listado acotado de código,
abrir carpeta de Boddy y abrir el grafo. Shell, eliminación, credenciales,
transferencia de archivos y cualquier otra acción no figuran. La lista,
la comprobación del objetivo y la confirmación son independientes de los
pesos. Nunca se interpreta una respuesta como comando del sistema.

También por CLI:

    .\target\debug\boddy-cli.exe plan-pc <pos-id> "pc quiero abrir el mapa de super grafo"
    .\target\debug\boddy-cli.exe usar-pc <pos-id> "pc esta boddy estudiando ahora" resident_status

En una prueba real, la confirmación incorrecta no ejecutó nada, la orden de
eliminación se rechazó incluso con confirmación de la clase incorrecta, y
las dos consultas de solo lectura (Resident y GPU) devolvieron resultados reales.

## Composición de dos operaciones

    .\target\debug\boddy-cli.exe componer <pos-id> "rust resta dos enteros y devuelve None si desborda" "rust calcula el valor absoluto sin desbordar i32"
    .\target\debug\boddy-cli.exe componer <pos-id> "python encuentra el divisor mas grande de los dos valores" "python multiplica el resultado por si mismo"

Los pesos eligen operaciones previamente verificadas. Un compositor tipado
arma la función y pruebas; se compila Rust o se ejecuta Python aislado en
data/distillation/compose-run-*. El oráculo calcula salidas independientes.
Los dos ejemplos reales pasaron 6/6 cada uno. No se ejecuta código libre
generado por el modelo: la validación de implementación no prueba que el
modelo comprendiera toda intención. No se modifican proyectos existentes.

Siguiente frontera: atención eficiente con contexto mayor, datos variados,
programas y exámenes que exijan transferencia. No declarar autonomía total
ni reemplazar Qwen en conversación general por estos pesos.