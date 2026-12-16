# Informe y evidencia

Contenido de este directorio y criterio para añadir.

## Qué se guarda aquí

- **Narrativa de decisión**: revisiones de issue, diagnósticos, contratos de test, handoffs.
  Formato `<fecha>-<issue>-<tema>.md`. Esto es lo que tiene valor después de cerrar la issue.
- **Resultados agregados**: un fichero pequeño por medición (summary, métricas finales,
  tablas comparativas) con su comando de reproducción indicado.
- **Herramientas de la evidencia**: los `.rs`/`.py` que generaron esa medición, cuando volver a
  generarla no sea trivial.

## Qué no se guarda

Salida de ejecuciones que se puede regenerar: volcados de páginas (`.jsonl`), logs de
compilación o de `clippy`, heap/profile (`.massif`, `.pgm`, `.stack`), capturas intermedias,
inventarios de corpus (`.json` de población), y cualquier blob grande de un solo uso.

Para esos casos la referencia correcta es **ruta + SHA-256 + comando**, no el fichero:

```text
Regenerar con: <orden exacta, con features y versiones de herramientas>
sha256 del resultado esperado: <hash>
```

Una prueba de esta decisión: antes de este criterio había 1.242 ficheros y 82,6 MB en este
directorio. El 82 % del peso estaba en 66 ficheros de volcado, 24 de ellos PDF sintéticos y 10
`.jsonl` con 35,8 MB. Sólo 30 documentos referenciaban algo de este directorio: no había índice,
así que el peso no se consultaba.

## Reglas de contenido

- Ningún nombre de cliente, documento personal o ruta de máquina (`/home/...`) en ficheros
  versionados: el repositorio es público.
- Los ficheros referenciados desde un informe se conservan, aunque sean voluminosos. Si hay que
  eliminarlos, se actualiza el informe en el mismo commit.
- Un cierre de sesión no añade evidencia nueva si la existente sigue siendo válida.
