---
description: Convierte una idea en un super prompt verificado y la ejecuta ahora
agent: build
---

Tu entrada en bruto es: $ARGUMENTS

## 1. Convertir la idea en un super prompt

Reescribe la idea anterior como un **super prompt** claro, autocontenido y ejecutable, con esta estructura (usa títulos Markdown y listas):

- **Objetivo**: una sola frase que diga qué se quiere lograr y por qué.
- **Contexto del proyecto**: qué archivos/documentos hay que leer primero (AGENTS.md, SPEC.md, ARCHITECTURE.md, tasks.md, módulo afectado, docs de unidad relevantes) y qué NO hace falta leer.
- **Alcance**: qué se toca y qué queda explícitamente fuera.
- **Restricciones**: reglas del repo que aplican (sin commit/push, sin dependencias nuevas salvo petición, módulos por concepto, interfaz pública, rutas desde kernel, documentación viva, etc.).
- **Plan de trabajo**: pasos numerados y concretos, incluyendo pruebas/verificaciones a ejecutar.
- **Criterios de aceptación**: condiciones verificables para dar por terminado.
- **Entregables**: archivos/cambios esperados.
- **Formato de respuesta final**: qué reportar al cerrar (ID/tarea, archivos, resultados de comandos, dudas).

Mantén el tono imperativo y directo, sin relleno. Si la idea es ambigua, toma la decisión más razonable y anótala en "Decisiones asumidas" dentro del super prompt.

## 2. Verificar el super prompt

Antes de ejecutarlo, revisa el super prompt y corrige lo que haga falta:

- Que el objetivo sea una sola cosa accionable (si mezcla varias, sepáralas en sub-tareas y prioriza la principal).
- Que el alcance y las restricciones no se contradigan.
- Que el plan incluya verificación (lint/tipos/tests/humo/docs-check) y no dependa de pasos manuales imposibles en este entorno.
- Que no falten rutas/archivos clave ni se asuman APIs no existentes; si algo no se puede confirmar, márcalo como "a verificar" dentro del plan.
- Que respete las reglas de `AGENTS.md` (no commit, no instalar dependencias, documentación viva).

Si detectas un hueco bloqueante, ajusta el super prompt (no preguntes al usuario; decide y documenta la decisión).

## 3. Ejecutarlo ahora

Sin pedir confirmación al usuario, **ejecuta el super prompt verificado en esta misma sesión** como si el usuario lo hubiera enviado ahora mismo:

- Trátalo como la tarea a realizar de principio a fin.
- Sigue su plan, verifica con los comandos indicados (hasta 3 iteraciones si algo falla) y cierra con el formato de respuesta que el propio super prompt pide.
- No repitas el super prompt completo en la respuesta final; solo actúa y reporta el resultado.

No hagas commit ni push.