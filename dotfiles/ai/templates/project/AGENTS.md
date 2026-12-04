# AGENTS.md — __PROJECT__

## Stack
<lenguaje, framework, base de datos y versión de cada uno>

## Comandos
- Instalar: <comando>
- Test: <comando>
- Lint y tipos: <comando>
- Arquitectura: <comando>
- Humo de importación: <comando>
- Rutas: <comando>
- docs-check: <comando>
- new-module: <comando>
- suite: <comando>
- Migraciones: <comando>
- Levantar prod: `cd src && docker compose up --build -d`
- Levantar dev: `cd src && docker compose -f docker-compose.dev.yml up --build`
- Rust (si aplica): `cargo fmt --check`, `cargo clippy`, `cargo test`
- Nuevo modulo: `uv run nuevo-modulo <nombre>` (o `python tools/nuevo_modulo.py <nombre>`)
- Tarea guiada: `/guiada <ID>` (el agente ejecuta, explica y demuestra; el humano decide y confirma)
- Idea a super prompt: `/idea <idea en bruto>` (convierte la idea en un super prompt verificado y la ejecuta ahora)

## Skills
- Skills instalados en `.agents/skills/` (espejo en `.claude/skills/`).
- `find-skills` viene instalado por defecto para descubrir e instalar más skills.
- Detalle y convenciones: `docs/SKILLS.md`.
- Actualizar: `npx skills update`. No edites a mano los `SKILL.md` instalados.

## Estructura
- `src/`: todo el código y la configuración de ejecución.
- Módulos por concepto de negocio; interfaz pública en `public.py`/`public.ts`.
- `kernel/`: paths, settings, registry, errores base, logging, tiempo, ids, paginación.
- Dependencias entre módulos: acíclicas, declaradas en `ARCHITECTURE.md`, verificadas por linter.
- Los documentos de un solo módulo viven junto a su código, nunca en `docs/`.

## Nunca
- Crear a mano lo que un generador produce; importar algo interno de otro módulo.
- Consultar tablas de otro módulo; poner lógica de negocio en interface o cli.py.
- Crear `utils/`, `helpers/`, `common/`; componer rutas con strings; leer `os.environ` fuera de `kernel/settings.py`.
- Usar `sys.path`, `PYTHONPATH` o imports relativos que salgan del módulo.
- Poner en `docs/` documentos de un solo módulo; editar a mano los bloques autogenerados.
- Usar `CMD` en un Dockerfile si el entrypoint puede hacerlo; editar un Dockerfile sin revisar su par dev.
- Montar volúmenes de código en producción; pinear versiones a mano; usar pre-releases.
- Añadir dependencias sin que la tarea lo pida; hacer commit o push.
- Editar `tasks.md` o tarjetas; tocar archivos fuera de los de la tarjeta; modificar pruebas para que pasen.
- Leer o imprimir lockfiles, `.venv`, `dist` o migraciones autogeneradas.
- Escribir `unsafe`, `unwrap`, `expect` o `panic` en rutas públicas sin ADR.
- Poner lógica en el crate de enlace; llamar a la extensión elemento por elemento.
- Ejecutar `cargo update` o `cargo add` salvo que la tarea lo pida; commitear `target/`.
- Ejecutar `docker build`, `docker compose up` ni instalaciones salvo que la tarea lo pida.
- Dejar un proceso en primer plano.
- Dejar un archivo fuente principal o módulo nuevo/modificado sin su `.md` de documentación viva (ver "Regla de Documentación Viva"); crear un `.md` por función o por cambio menor.

## Regla de Documentación Viva (Obligatoria)
- **Granularidad:** un `.md` por **archivo fuente principal o módulo**, no por función ni por cambio menor. Funciones públicas complejas se documentan como sección dentro del `.md` de su archivo/módulo. Cambios menores (renombres, ajustes internos, fixes triviales) solo actualizan la sección afectada, sin crear archivos. Usa `docs/templates/unidad.md`, junto al código o en la carpeta del módulo.
- **Contenido (denso y conciso, máximo 80–120 líneas):** propósito; interfaz pública/contrato (entradas, salidas, errores); dependencias (módulos/servicios/eventos a los que se conecta); invariantes; qué NO hacer al modificar. Prioriza contratos y conexiones sobre prosa; ejemplo mínimo solo si aclara el contrato.
- **Para ti (el agente):** Cuando vayas a modificar código existente, lee PRIMERO estos `.md` locales en lugar de escanear todo el árbol o abusar de MCPs. Deben bastar para entender la pieza sin releer el código.

## Reparto de trabajo
El humano orquesta: decide, cuestiona y verifica. El agente ejecuta. Ninguna tarea le pide al humano escribir código ni configuración; solo lo que exige su identidad o sus secretos (login, credenciales).
- `[DELEGAR]`: modo delegado.
- `[GUIADA]`: modo guiado, solo en sesión interactiva con `/guiada <ID>`. Si no puedes preguntar, para y repórtalo.

## Cómo trabajas (modo guiado)
Manda `/guiada`. Valen los límites de este archivo, con dos cambios: paras a esperar al humano en cada punto de control, y puedes levantar servicios o instalar lo que la tarjeta pida si él lo aprueba (deja detenido lo que levantes).

## Cómo trabajas (modo delegado)
Trabajas sin supervisión: nadie contesta preguntas mientras corres. Decide con lo que dicen tu tarjeta, el README del módulo y este archivo; si algo no está claro, para y repórtalo.

1. Lee SOLO tu tarjeta `docs/tasks/<ID>.md` y los documentos o secciones que cita. No explores el árbol ni leas SPEC.md entero.
2. Haz únicamente la tarea que te pidan por ID, solo si es [DELEGAR] (las [GUIADA] van por el modo guiado) y sus dependencias figuran como hechas en `tasks.md`.
3. Toca SOLO los archivos que lista la tarjeta. Si necesitas otro, para y dilo.
4. Las pruebas de aceptación de la tarjeta son la especificación. Si no existen o no fallan antes de implementar, para y repórtalo (salvo que tu rol sea escribirlas). Nunca cambies una prueba para que pase.
5. Escribe un plan de máximo 3 líneas y continúa sin esperar respuesta.
6. Implementa respetando los límites entre módulos, nombres explícitos y tipos estrictos; rutas y opciones solo desde el kernel. Luego corre la verificación de la tarjeta y los comandos de este archivo. No releas archivos que ya leíste; usa las opciones de salida corta de cada comando.
7. Antes de cerrar, verifica estructura de módulos, coherencia de Dockerfiles/docker-compose (servicios, redes, volúmenes, entrypoints) y conexiones (humo de importación, URLs/puertos desde el kernel, healthchecks) en **un solo comando encadenado con `&&`** y salida corta (`-q`, `--tb=short`, etc.). Reintenta solo si algo falla: corrige y vuelve a ejecutar únicamente el comando/paso fallido, sin repetir verificaciones que ya pasaron (máximo 3 reintentos). Si persiste, PARA y reporta el comando exacto y su salida.
8. Por cada archivo fuente principal o módulo nuevo/modificado (no por función ni cambio menor): crea o actualiza su `.md` según "Regla de Documentación Viva" (máximo 80–120 líneas: propósito, contrato, dependencias, invariantes, qué NO hacer). Actualiza también los documentos que la tarjeta lista (README, unidad, STACK o DATA del módulo; Unreleased del CHANGELOG) y corre `docs-check --write`. Al modificar código existente, lee PRIMERO estos `.md` locales en lugar de escanear el árbol o abusar de MCPs.
9. No hagas commit ni push, no instales dependencias salvo que la tarea lo pida, no edites `tasks.md` ni tarjetas.
10. Responde en 10 líneas como máximo: ID, archivos cambiados, resultado de cada comando (ok / falla) y dudas o decisiones tomadas. No pegues código ni el diff: lo reviso con git.
