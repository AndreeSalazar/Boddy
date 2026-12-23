# Revision MoE integrada: pesos reales, Rust CPU + SSD

El clasificador experimental de autorrevision (33.614.863 parametros,
8 expertos) entrenado en PyTorch CUDA ahora se usa desde dialogo local:
no es un simulador de pesos ni implica conciencia. Qwen 9B sigue siendo el
generador de prosa, Rust el controlador y SUPER GRAFO la fuente recuperada.

- Se lee el safetensors local con offsets, formas y huellas SHA256 por tensor
  congelados en training/review-moe-v1.lock.json. No se deserializa codigo.
  El lector comprueba tamano de archivo y ruta sin enlaces; solo trae
  encoder, router, cabeza y expertos seleccionados. No carga otros pesos.
- Top-2: 8.430.607 pesos activos, 33.722.428 bytes leidos por inferencia.
  Top-4: 16.825.359 pesos activos, 67.301.436 bytes. El nivel de esfuerzo
  aumenta si la prediccion discrepa del contrato Rust o confianza <0.8.
  La memoria del SO puede servir los bytes desde cache; no son mediciones
  de trafico fisico SSD. El indicador de confianza no esta calibrado.
- Contrato: el MoE asesora sobre siguiente paso con hechos estructurados
  del host. No dirige acciones del PC ni aumenta permisos. La regla Rust
  no_std siempre prevalece. No selecciona expertos generativos ni prueba
  verdad de las afirmaciones, y no constituye razonamiento humano.
- Paridad sobre los 384 pares estado/dominio reservados del examen
  original: CPU Rust y GPU PyTorch coinciden 384/384 tanto top-2 como
  top-4; ambos 383/384 correctos, supervisor 384/384. 768 evaluaciones
  en 47.023s. Muestra top-2 41 a 46 ms en el proceso de prueba.
- Dialogo real: (96/8+7)*(15-3)-5*4 = 208 comprobado en Rust, MoE recomienda
  responder; modulo ficticio sin evidencia activa investigar y cero
  llamadas LLM con /razona-memoria; ficha suma segura i32 activa verificar,
  consejo conversacional normal activa investigar si no tiene evidencia.
- /razona-memoria (en ingles /reason-memory) exige coincidencia pertinente
  vigente segun filtro lexico del host, se abstiene ante ausencia; no
  garantiza inferencia semantica correcta. /razona permite prosa abierta
  etiquetada sin verificacion factual. No se evalua el razonamiento libre
  con el examen estructurado.
- Pruebas workspace y Clippy correctos en repeticion. Un fallo intermitente
  de biblioteca preexistente no relacionado con el cambio se repitio
  aisladamente y luego toda la suite paso sin modificar esa prueba.

Comandos:
  boddy-cli moe-revision-vivo
  boddy-cli dialogo (JSON question)
Evidencia: evals/review-moe-rust-live-v2.json y evals/review-moe-dialogue-v1.json.
El checkpoint local corresponde al informe metacognition-moe-v1; no se
promueven otros pesos ni se guardan datos privados, ni cambios externos.
