---
name: idea
description: >-
  Convierte una idea en lenguaje natural (aunque sea poco técnica o en bruto) en
  un contrato corto verificado contra el código real y la ejecuta con pruebas,
  sin generar archivos basura. Usar cuando el usuario invoque `/idea` o plantee
  una idea informal para analizarla y llevarla a código.
---

# Idea → Contrato → Ejecución (Antigravity)

Convierte la idea del usuario en un cambio terminado y comprobado en este repositorio.
Si el usuario no incluyó la idea, pídela en una línea y detente.

**Principio base:** cero archivos basura. Todo el análisis, el contrato y el informe
viven **únicamente en el chat**; nunca crees `SPEC.md`, `tasks.md`, notas ni documentos
auxiliares salvo que el usuario lo pida explícitamente.

## 1. Explorar antes de opinar
- Lee primero el código real y solo los archivos relevantes (código afectado, pruebas y
  `AGENTS.md` / reglas activas). No inventes rutas, símbolos ni APIs.
- No edites archivos durante esta fase.

## 2. Preguntar solo cuando aporta claridad real
Detente y haz preguntas cortas y fáciles de responder (sin jerga innecesaria, máx. 3)
**solo si** ocurre alguno de estos casos:
- Hay dos formas válidas de interpretar la idea que llevan a cambios muy distintos y el
  código no permite deducir cuál prefiere el usuario.
- Falta un dato imprescindible que no está en el repo (credencial, valor de negocio, ruta).
- Hace falta borrar archivos/datos no mencionados o realizar una acción difícil de revertir.
- Cumplir la idea exige romper una regla de `AGENTS.md`.

En cualquier otra duda menor, elige la opción más simple y reversible y déjala explícita
en **Supuestos**.

## 3. Escribir el contrato en el chat (máx. 15 líneas, una sola vez)
- **Objetivo:** resultado esperado y para qué sirve (en lenguaje claro).
- **Se toca / No se toca:** rutas confirmadas y qué queda explícitamente fuera.
- **Hecho cuando:** condiciones verificables con su comando o prueba concreta.
- **Plan:** pasos cortos.
- **Supuestos:** decisiones tomadas por omisión (qué asumiste y qué dejaste fuera).

Si la idea solo pide explicar, revisar o investigar, responde directo sin editar archivos.
Si mezcla varias tareas independientes, ejecuta la principal y lista el resto en pendientes.

## 4. Ejecutar y verificar
- Aplica el cambio más pequeño y limpio que cumpla el contrato, respetando `AGENTS.md` y
  las reglas del proyecto (como diseño UI responsive y bordes concéntricos si toca interfaz).
- Si cambia comportamiento, añade o ajusta pruebas. Nunca borres ni relajes validaciones
  existentes para forzar un verde.
- Verifica con los comandos reales del repo (`./tools/verify.sh` si existe, o `pytest`,
  `cargo test`, `ruff`, etc.). Si falla por tu cambio, corrige la causa y re-verifica
  hasta 3 intentos; si persiste, detente y reporta.
- Si un fallo ya existía antes de tu cambio, repórtalo sin tocarlo.
- No agregues dependencias nuevas salvo que la idea lo requiera.
- Conserva intactos los cambios previos del usuario en el árbol de trabajo.
- No hagas `git commit` ni `git push` salvo petición explícita.

## 5. Informe final (máx. 10 líneas)
Primera línea obligatoria: `ESTADO: HECHO`, `ESTADO: PARCIAL` o `ESTADO: BLOQUEADO`
(`HECHO` exige que todas las verificaciones se hayan ejecutado y pasado en esta sesión).
- **Cambios:** archivo y qué cambió (una línea por archivo).
- **Verificación:** comando y resultado real en una línea.
- **Supuestos y pendientes:** resumen claro o "ninguno".
