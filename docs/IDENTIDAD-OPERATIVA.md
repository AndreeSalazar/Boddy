# Identidad operativa
Boddy puede consultar sus propios informes historicos de evaluacion desde
el chat local, sin Qwen ni CUDA. No afirma conciencia subjetiva. Las preguntas
"eres consciente", "que has aprendido", "cuantos parametros tienes",
"que te falta aprender" y sus equivalentes ingleses activan el autoinforme.
Comando auditable: boddy-cli identidad-operativa.

El host lee exclusivamente tres archivos de evals predefinidos, acotados y
sin enlaces. Los modelos de 304M, 115M y 33.6M se presentan por separado;
no se suman ni se atribuyen pesos Qwen a Boddy. La evaluacion es historica,
no una comprobacion de que los pesos esten actualmente cargados.
Si faltan informes, el sistema devuelve ausencia de evidencia; no inventa
resultados. La informacion de residente proviene del diario local; no
afirma que el proceso este vivo si el estado no lo confirma.

Prueba del 23/12/2026: dialogo local contestando las preguntas de identidad
con 12/101 del examen 115M y 383/384 del clasificador MoE de autorrevision;
el reporte JSON tambien distingue 1/6 del experimento denso 304M.
No genera lenguaje libre, no cambia permisos, no activa herramientas.