# Flujo de agentes — __PROJECT__

Roster: planner, test-writer, builder, reviewer, security-reviewer, docs-keeper.
Flujo por tarea: test-writer → builder → verificación → reviewer (+ security si aplica) → docs-keeper → revisión humana.
Paralelismo: por defecto ninguno (un agente, secuencial). Solo si el humano lo pide: tareas sin dependencia y archivos disjuntos, máx. 2-3 sesiones `tools/tarea.sh` en paralelo, cada una con su modelo fijo.
Tabla Rol | Qué decide | Nivel de modelo (fuerte/medio/económico) la asigno yo.
Tareas [GUIADA]: un solo agente en sesión interactiva con `/guiada Txx`; sin paralelismo.
