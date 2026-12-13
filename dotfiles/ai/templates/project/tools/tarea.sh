#!/usr/bin/env bash
# Lanza una tarea [DELEGAR] de tasks.md con el modelo y esfuerzo de su Nivel,
# fijados al arrancar para no romper la caché a mitad de sesión.
#
# Uso: tools/tarea.sh T03 [--model X] [--effort Y] [extra args de claude]
#   Nivel 1 -> haiku/low   Nivel 2 -> sonnet/medium   Nivel 3 -> opus/high
# Solo imprime el informe final del agente (el trabajo intermedio no se muestra).
set -euo pipefail

id="${1:?Uso: tools/tarea.sh Txx [--model X] [--effort Y]}"
shift
root="$(cd "$(dirname "$0")/.." && pwd)"
tasks="$root/tasks.md"

# Fila de la tabla: | ID | Hito | Tipo | Nivel | ...
row="$(grep -E "^\|[[:space:]]*${id}[[:space:]]*\|" "$tasks" || true)"
[[ -n "$row" ]] || { echo "No encuentro $id en tasks.md" >&2; exit 1; }
tipo="$(awk -F'|' '{gsub(/ /,"",$4); print $4}' <<<"$row")"
nivel="$(awk -F'|' '{gsub(/ /,"",$5); print $5}' <<<"$row")"

if [[ "$tipo" != "[DELEGAR]" ]]; then
  echo "$id es $tipo: ábrela en sesión interactiva con  /guiada $id" >&2
  exit 2
fi

case "$nivel" in
  1) model=haiku;  effort=low ;;
  3) model=opus;   effort=high ;;
  *) model=sonnet; effort=medium ;;
esac

# Permite sobrescribir: tools/tarea.sh T03 --model sonnet
while [[ $# -gt 0 ]]; do
  case "$1" in
    --model)  model="$2"; shift 2 ;;
    --effort) effort="$2"; shift 2 ;;
    *) break ;;
  esac
done

echo "▶ $id · Nivel $nivel · $model/$effort" >&2
cd "$root"
exec claude -p "Haz la tarea $id siguiendo el modo delegado de AGENTS.md." \
  --model "$model" --effort "$effort" "$@"
