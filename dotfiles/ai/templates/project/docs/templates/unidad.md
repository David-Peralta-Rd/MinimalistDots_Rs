---
modulo: <nombre>
tipo: unidad
estado: borrador
resumen: <una línea>
---

# <nombre>

## Qué es y por qué existe
<texto: propósito, problema que resuelve, por qué se creó y no se reutilizó otra cosa>

## Dónde vive y quién lo usa
- Archivo de código: `<ruta exacta>`
- Ubicación en runtime/Studio (si aplica): `<ruta>`
- Quién lo llama (consumidores): <lista de archivos/módulos/servicios/eventos que lo invocan>
- A quién llama (dependencias): <lista de archivos/módulos/servicios/eventos que invoca>

## Cómo se usa
```python
# ejemplo mínimo y ejecutable
```

## Cómo NO se usa
<al menos un caso erróneo, qué pasa si se usa mal y por qué falla>

## Contrato
- Entradas: <parámetros, tipos, rangos válidos, obligatorios/opcionales>
- Salidas: <valores de retorno, tipos, efectos secundarios>
- Errores: <qué errores puede lanzar/retornar y en qué condiciones>
- Invariantes / precondiciones: <qué debe cumplirse antes de llamar>

## Constantes, configuración y estado
- Constantes internas relevantes (nombres y valores).
- Estado que mantiene (memoria, persistencia, alcance: por jugador / global / por instancia).
- Configuración ajustable y dónde se define.

## Conexiones y flujo
<diagrama textual o lista paso a paso de cómo fluye la información entre este archivo y el resto del sistema; eventos/remotes que emite o escucha>

## Notas de implementación
<decisiones técnicas, por qué se hizo así, limitaciones conocidas, TODOs, cosas que NO hacer al modificar>

## Para investigar
- <términos exactos, archivos relacionados, símbolos a buscar>
