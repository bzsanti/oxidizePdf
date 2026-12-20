# Diseño TDD — orden de lectura visual para streams barajados (#899)

Issue: #899 — fix(text): visual reading order for shuffled content streams —
https://github.com/bzsanti/oxidizePdf/issues/899
Rama de repro: `research/issue-899-reading-order` (`b6df72e7`), test
`oxidize-pdf-core/tests/issue_899_reading_order_shuffled_test.rs`.

> Nota (QR de #936, hallazgo 7): todas las referencias `archivo:línea` de este
> documento son de la revisión diagnosticada (`develop` `57cf669a`, pre-#932).
> Tras el refactor `680a2452` los símbolos citados se han movido (por ejemplo
> `emit_leaf` vive ahora más abajo en `flat_reading_order.rs`); buscar por
> nombre, no por número de línea.

## Diagnóstico verificado sobre develop (`57cf669a`)

El modo opt-in `TextExtractor::with_reading_order(true)` no recupera orden
visual para un monofcolumna con líneas emitidas barajadas. La cadena:

1. Cada salto `Tm` con |dy| > `newline_threshold` abre un grupo de línea
   (`record_line_group`, `src/text/extraction.rs:4267-4306`). En el fixture,
   6 grupos con cajas correctas en espacio de página, apilados en orden de
   emisión.
2. `finish_run` (`src/text/extraction.rs:1778-1806`) llama a
   `flat_reading_order::reading_order` con `READING_ORDER_CFG`
   (`horizontal_k: 1.0`, `vertical_k: 1.5`, `src/text/extraction.rs:4650-4653`).
3. En `src/text/flat_reading_order.rs`: `find_column_gap` no ve hueco (todas
   las cajas arrancan en x=72); `find_section_gap` descarta el hueco de 8 pt
   (ratio 0.67 < 1.5·mediana-glifo). `cut_recursive` cae en `(None, None) =>`
   `emit_leaf` (`:110-113`), y `emit_leaf` (`:145-149`) devuelve los índices
   en orden de emisión. Permutación identidad: el texto sale barajado.

La hoja-stream no es un descuido: estaba medida como mejor en el corpus
(misplaced-rate `t3-stress-reading-order` 0.2255 vs hoja geométrica peor;
cabecera de `tests/differential_order_test.rs`). Retirar la regla de tajo o
bajar `vertical_k` para forzar cortes por interlineado regresaría ese gate y
alteraría la semántica de «sección significativa» del cut. El defecto real es
más estrecho: **dentro de una hoja indivisible no hay ninguna señal
geométrica**; todo orden entre bloques apilados verticalmente queda a merced
del stream.

## Diseño: orden de bandas dentro de la hoja

Cambio contenida en `emit_leaf` (`src/text/flat_reading_order.rs:145-149`):

- Agrupar las cajas de la hoja en **bandas horizontales** por solape en Y,
  con el mismo factor `0.2·min(altura)` que usan `sort_and_merge_fragments`
  y `visual_lines::reconstruct`, pero forma de comparación distinta: la hoja
  plana une por solape de intervalos contra el techo creciente de la banda;
  la ruta posicionada ancla en la cabecera de línea y compara distancia
  absoluta de baselines. (Corregido en la revisión QR 2026-12-19, hallazgo 1:
  «misma semántica» era falso.)
- Ordenar las bandas top-to-bottom (y descendente en espacio PDF, `total_cmp`),
  **conservando el orden de emisión dentro de cada banda** (desempate entre
  bandas degeneradas/iguales: índice mínimo de la banda).
- Guardas: si alguna coordenada de la hoja no es finita, o no hay al menos dos
  bandas distinguibles, la permutación es identidad (streams degenerados del
  tipo `adversarial_inputs_do_not_panic` conservan su contrato).

Propiedades que hacen segura la regla:

1. **Identidad en documentos ordenados**: si el stream ya emite bandas de
   arriba-abajo, el orden de bandas es el orden de emisión → la identidad
   byte-a-byte del §5.2 (`tests/issue_448_reading_order_wiring_test.rs`) se
   mantiene para el caso normal, incluido el fixture de contenido completo.
2. **No toca columnas**: líneas de dos columnas sin corte comparten banda-y →
   mismo orden relativo que hoy (el mix de intercalado no empeora; sigue
   siendo dominio del corte X con `horizontal_k`, unchanged).
3. **Repara el defecto del issue**: 6 bandas monocoluna barajadas → sort
   top-to-bottom recupera `TARGET_ORDER` exactamente.
4. **Sin cambio de superficie pública**: ni API ni flags nuevos; el gate
   SemVer (cargo-semver-checks, baseline crates.io) no ve el cambio de
   comportamiento del modo opt-in. Precedente de fix de comportamiento
   aceptado como minor: #910.

No-objetivos (se declaran en doc, no se tocan):

- Espacio no rotado: el modo flat sigue paginando sin aplicar `/Rotate`
  (techo §5.1 documentado; el camino posicionado quedó fijado por #910).
- Grupos ya fusionados por el heurístico de newline (techo §5.1): fuera de
  alcance; si dos líneas caen en un grupo ningún XY-cut las separa.
- `visual_line_order` mantiene precedencia sobre `reading_order` (l.884-890).
- `XYCutReadingOrder` del pipeline de partición es otra superficie; no se usa
  ni se modifica.

## Pasos TDD

1. **RED**: llevar el test del repro desde `b6df72e7` a develop y quitar el
   `#[ignore]` de `reading_order_mode_recovers_visual_top_to_bottom`; los dos
   contratos documentados (default=stream, contenido completo) se conservan
   como fijación.
2. **GREEN**: implementar bandas en `emit_leaf` + tests de unidad nuevos:
   dos bandas invertidas → ordenadas; misma banda → emisión; coordenadas no
   finitas → identidad; bandas con y-igual → índice.
3. **Actualizar fijaciones del defecto** en
   `src/text/flat_reading_order_tests.rs:90-158`
   (`horizontal/vertical_threshold_degrades_on_both_sides`,
   `single_column_in_reading_order_is_the_identity_permutation`): aserciones
   «stream order stands» sobre hojas apiladas pasan a esperar orden de bandas;
   los casos identidad-cuando-ya-ordenado se mantienen.
4. **Corpus/gates**: `tests/differential_order_test.rs` no debe degradar
   `t3-stress-reading-order` (0.2255); si mejora, regenerar baseline con
   nota. suites completas: contratos de texto (`tests/common/text_contracts`
   — default sigue stream), planos `389/390/408/447/495`, `448` wiring,
   `868/870` visual-line, `910/911`, OmniDocBench y Corpus en CI.
5. **Docs**: reescribir el techo de `emit_leaf` en la cabecera de
   `flat_reading_order.rs` y el doc de `with_reading_order` (extraction.rs
   l.857-866): «hojas indivisibles se ordenan por bandas verticales; dentro de
   banda, orden de emisión».

## Riesgos conocidos

- Documentos con stream lógicamente ordenado pero verticalmente invertido
  (p. ej. relleno de formularios en orden de tabulación, marcas de agua al
  final) verán invertirse el orden entre bandas en el modo opt-in. Es el
  trade-off medible del gate diferencial; si la nightly lo degrada, se
  documenta y se ajusta el umbral de fusión de bandas, no la regla.
- La fachada PlainText (`src/text/plaintext/extractor.rs:166`) hereda el
  cambio para callers con `preserve_layout` en su config; sin contratos
  fijados hoy contra hoja-stream en esa fachada.

## Criterio de aceptación (del issue)

- `with_reading_order(true)` devuelve el orden visual del fixture barajado con
  F1 de contenido 1.0 y orden 1.0 (test portado sin `#[ignore]`).
- Default (`false`) y `extract_text()`: sin cambio (byte-identity conservada).
- Comportamiento documentado en el modo y en `flat_reading_order.rs`.
- Regresiones cubiertas: contraejemplo + columnas/tablas representativas
  (bandas no mezclan columnas; suites planas arriba).
