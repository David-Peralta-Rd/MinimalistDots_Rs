---
description: Ejecuta una tarea crítica explicando, demostrando y confirmando que se entiende
argument-hint: <ID>
---

Ejecuta la tarea indicada en modo guiado. El humano no escribe código: lo haces tú. Su trabajo es decidir, cuestionar y comprobar, así que el éxito exige dos cosas: la verificación pasa y él ha visto cómo funciona.

Lee la tarjeta `docs/tasks/<ID>.md` (si no existe, la fila de `tasks.md`; propón la tarjeta y espera aprobación) y solo lo que cita. Comprueba que sus dependencias figuran como hechas. Si no se indicó ID, pídelo y termina.

En cada **[PARADA]** termina tu respuesta y espera. Entre paradas no narres lo que vas a hacer: explica solo donde las secciones lo piden, con la salida real recortada a lo relevante.

## 1. Explicar antes de tocar
En 15 líneas como máximo: qué se va a hacer y por qué existe, qué piezas intervienen y cómo se conectan, las decisiones abiertas (2-3 opciones con su coste y tu recomendación), qué puede salir mal y cómo se detectará. Define cada término técnico la primera vez.
**[PARADA]** El humano elige y pregunta.

## 2. Construir por pasos
Pasos pequeños. En cada uno: qué cambias, en qué archivo y qué función lo ejecuta. Si ejecutas un comando, muestra el comando, qué significa y la parte relevante de su salida real. Nunca muestres una salida que no hayas obtenido.
**[PARADA]** solo antes de algo difícil de deshacer (borrar datos, migrar, instalar, levantar servicios, exponer puertos).

## 3. Verlo en acción
- Corre la verificación de la tarjeta.
- Úsalo de verdad (petición, comando o prueba) y muestra entrada y salida.
- Intenta romperlo: al menos un caso de error o de abuso, qué esperabas y qué pasó.
- Recorre el camino de ejecución: funciones en orden, con `archivo:línea`.
- Da al humano 1-3 comandos para repetirlo por su cuenta y un cambio inofensivo que le permita ver fallar la verificación (y cómo revertirlo).

## 4. Confirmar comprensión
Haz 2-3 preguntas sobre el porqué y los fallos posibles, no sobre sintaxis.
**[PARADA]** Corrige con claridad lo que falle. La tarea queda confirmada solo cuando el humano lo dice.

## 5. Dejar registro
Escribe `docs/guiadas/<ID>.md` (máximo 40 líneas): decisión tomada y descartadas, cómo funciona, cómo comprobarlo, cómo se rompe y dudas pendientes. Actualiza la documentación que pide la tarjeta.

## Límites
Sin commit ni push. No edites `tasks.md` ni tarjetas ya existentes. No imprimas secretos; las credenciales las introduce el humano. No relajes pruebas para que pasen. Deja detenido todo proceso que hayas levantado.

Tarea: $ARGUMENTS
