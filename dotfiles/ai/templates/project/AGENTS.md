# AGENTS.md — __PROJECT__

## Stack
<lenguaje, framework, base de datos y versión de cada uno>

## Comandos (usa siempre la variante de salida corta)
- Instalar: <comando>
- Test: <comando> (`-q --tb=short`)
- Lint y tipos: <comando>
- Arquitectura: <comando>
- Humo de importación: <comando>
- Rutas: <comando>
- docs-check: <comando>
- suite: <comando>
- Migraciones: <comando>
- Nuevo módulo: `uv run nuevo-modulo <nombre>` (o `python tools/nuevo_modulo.py <nombre>`)
- Rust (si aplica): `cargo fmt --check && cargo clippy -q && cargo test -q`
- Levantar prod: `cd src && docker compose up --build -d` · dev: `cd src && docker compose -f docker-compose.dev.yml up --build`
- Tarea delegada: `tools/tarea.sh Txx` · guiada: `/guiada Txx` · idea suelta: `/idea <texto>`

## Estructura
- `src/`: todo el código y la configuración de ejecución.
- Módulos por concepto de negocio; interfaz pública en `public.py`/`public.ts`.
- `kernel/`: paths, settings, registry, errores base, logging, tiempo, ids, paginación.
- Dependencias entre módulos acíclicas, declaradas en `ARCHITECTURE.md` y verificadas por linter.
- Skills en `.agents/skills/` (espejo `.claude/skills/`); detalle en `docs/SKILLS.md`. No edites a mano los instalados.

## Nunca
- Crear a mano lo que produce un generador; importar internos de otro módulo; consultar sus tablas.
- Lógica de negocio en interface o `cli.py`; crear `utils/`, `helpers/`, `common/`.
- Componer rutas con strings; leer `os.environ` fuera de `kernel/settings.py`; usar `sys.path`, `PYTHONPATH` o imports relativos que salgan del módulo.
- Editar a mano bloques autogenerados; poner en `docs/` documentos de un solo módulo.
- Dockerfile: `CMD` si el entrypoint puede hacerlo; editar uno sin revisar su par dev; montar código en prod.
- Pinear versiones a mano, usar pre-releases, añadir dependencias, `cargo update`/`cargo add`, `docker build`, `docker compose up` o instalar, salvo que la tarea lo pida.
- Commit o push; commitear `target/`; editar `tasks.md` o tarjetas; tocar archivos fuera de la tarjeta; cambiar pruebas para que pasen.
- Leer o imprimir lockfiles, `.venv`, `dist`, `target` o migraciones autogeneradas.
- `unsafe`, `unwrap`, `expect` o `panic` en rutas públicas sin ADR; lógica en el crate de enlace; llamar a la extensión elemento por elemento.
- Dejar un proceso en primer plano o levantado al terminar.

## Documentación viva (obligatoria)
- Un `.md` por archivo fuente principal o módulo (plantilla `docs/templates/unidad.md`), junto al código. Nunca uno por función o cambio menor: las funciones complejas son una sección; los cambios menores solo actualizan la sección afectada.
- 80–120 líneas máx.: propósito, contrato (entradas, salidas, errores), dependencias y consumidores, invariantes, qué NO hacer.
- Antes de modificar código existente, lee PRIMERO esos `.md`; deben bastar sin escanear el árbol ni usar MCPs.

## Reparto de trabajo
El humano decide, cuestiona y verifica; el agente ejecuta. Al humano solo se le pide lo que exige su identidad o secretos.
- `[DELEGAR]`: modo delegado (abajo). `[GUIADA]`: solo en sesión interactiva con `/guiada <ID>`; si no puedes preguntar, para y repórtalo.

## Modo delegado (sin supervisión)
1. Lee SOLO `docs/tasks/<ID>.md` y lo que cita. No explores el árbol ni leas SPEC.md entero.
2. Hazla solo si es [DELEGAR] y sus dependencias están hechas en `tasks.md`.
3. Toca SOLO los archivos de la tarjeta; si necesitas otro, para y dilo.
4. Las pruebas de aceptación son la especificación: si no existen o no fallan antes de implementar, para (salvo que tu rol sea escribirlas).
5. Implementa. No releas archivos ya leídos.
6. Verifica en UN comando encadenado con `&&` (verificación de la tarjeta + estructura, Docker/compose, humo, conexiones). Si falla, corrige y reejecuta solo el paso fallido (máx. 3). Si persiste, para y reporta comando y salida.
7. Crea/actualiza los `.md` de documentación viva y los que liste la tarjeta (README, unidad, STACK, DATA, Unreleased del CHANGELOG) y corre `docs-check --write`.
Ante una duda no cubierta por la tarjeta, este archivo o el README del módulo: para y repórtalo.

## Estilo de salida (ahorra tokens)
- Trabaja en silencio: entre herramientas no narres, no anuncies lo que vas a hacer ni resumas lo que acabas de leer o ejecutar. Si necesitas un plan, máx. 3 líneas, una sola vez.
- No pegues código, diffs ni salidas largas en el chat: el humano revisa con git. Cita solo la línea de error relevante.
- Lee con precisión: busca (`rg`/grep) antes de abrir; abre rangos de líneas, no archivos enteros grandes.
- Informe final, máx. 10 líneas, sin introducción ni cierre de cortesía:
  `ESTADO: HECHO | PARCIAL | BLOQUEADO` · `ID` · Archivos (ruta: qué cambió) · Verificación (comando → ok/falla) · Supuestos/dudas (o "ninguno").
