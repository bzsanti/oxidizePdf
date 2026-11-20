# Contrato de pruebas para JBIG2 y CCITT (#882)

El contrato se divide en decodificación válida completa, rechazo explícito de
datos inválidos, recuperación normativa identificable y presupuesto aplicado
durante toda la operación. Cada vector de conformidad o corpus debe registrar
origen, licencia, checksum, configuración PDF/codec, dimensiones y bytes/píxeles
esperados. Un resultado `Ok` vacío o parcial no satisface el contrato.

## Contrato público de `decode_stream_with_limit`

| ID | Entrada | Resultado exigido |
|---|---|---|
| API-01 | Página JBIG2 válida, tamaño exacto del output | `Ok`, bytes de bitmap completos, largo exacto a partir de dimensiones/stride. |
| API-02 | Mismo stream, límite menor al output | Error de límite antes de construir/devolver el output sobredimensionado. |
| API-03 | Página CCITT válida, límite exacto | `Ok`, samples CCITT completos con padding de fila y polaridad PDF correctos. |
| API-04 | Filtro CCITT/JBIG2 en cadena | Cada fase respeta el presupuesto común; el resultado de cada filtro es input del siguiente en orden PDF. |
| API-05 | `DecodeParms` por nombre/array y referencias del documento | Parámetros asociados al filtro correcto; referencias inválidas/circulares son error. |
| API-06 | `JBIG2Globals` como stream PDF indirecto válido | Globales resueltos/decodificados una vez, limitados y compartidos con la página. |
| API-07 | Globals malformados, ausentes cuando son requeridos o superiores al presupuesto | Error tipado; nunca ignorar el global ni producir imagen parcial como éxito. |
| API-08 | Dimensiones, segmentos, referencias o memoria temporal superan límite | Error de recursos previo a la asignación que rebasaría el límite. |
| API-09 | Entrada truncada/malformada o segmento reservado | Error explícito salvo recuperación autorizada por norma, registrada como tal. |
| API-10 | Sin página imagen completa | Error; no sintetizar `[0]` como una imagen válida. |

## JBIG2 — matriz de pruebas de conformidad

Cada tipo requiere sintaxis positiva mínima, variantes válidas, truncamiento por
campo, valores fuera de rango y presupuesto excedido. Los casos no se consideran
implementados al probar solamente parsing de flags.

| ID | Requisito T.88 | Casos obligatorios y oráculo |
|---|---|---|
| JBG-01 | Segment header y organization | Sequential/random, long/short referred numbers, page association, indeterminate lengths, retention bits, EOF, exact payload boundaries. Vectores normativos y differential oracle. |
| JBG-02 | Reglas de referencias (§7.3.1) | Referencia previa válida, inexistente, hacia segmento futuro, tipo prohibido, cantidad inválida, segment number wrap/width. Oráculo: validación estructural normativa. |
| JBG-03 | Generic region (§6.2, §7.4.6) | Arithmetic templates 0–3, adaptive pixels, typical prediction on/off, MMR, all dimensions and row termination. Fixtures separados por parámetro. |
| JBG-04 | Generic refinement (§6.3, §7.4.7; types 40/42/43) | Referencia/missing reference, templates, offsets, dimensions diferentes, immediate/intermediate/lossless. Comparar bitmap exacto. |
| JBG-05 | Text region (§6.4, §7.4.3; types 4/6/7) | Arithmetic/Huffman, strip size, transposed, reference corner, combination op, all standard tables, OOB, refinement on/off, instance counts and placement. |
| JBG-06 | Symbol dictionary (§6.5, §7.4.2; type 0) | Arithmetic/Huffman, height classes, export flags, referred dictionaries, refinement/aggregate coding, number of symbols, malformed counts. Assert every bitmap and exported order. |
| JBG-07 | Halftone region (§6.6, §7.4.5; types 20/22/23) | MMR/arithmetic bit planes, skip bitmap, default pixel, grid dimensions/origin/vectors, pattern references, combination ops. Assert rendered pixels. |
| JBG-08 | Pattern dictionary (§6.7, §7.4.4; type 16) | MMR/arithmetic templates including amendments, pattern width/height, gray max, collective bitmap split and resource overflow. Assert each pattern. |
| JBG-09 | Huffman Annex B + custom table (§7.4.13; type 53) | B.1–B.15 exact values, OOB/low/high range escapes, custom table segment parse/use, invalid codes and table references. Normative vectors/differential. |
| JBG-10 | Arithmetic Annex A/E | IA, IAID, context reset/persistence, typical prediction, arithmetic termination and truncated input. Normative test vectors/differential. |
| JBG-11 | Pages and composition (§7.4.8–11, §8) | All combination operators, default pixel, dimensions, page numbering, stripes and unknown height, end-of-stripe/page/file semantics, multiple pages. Exact pixels/dimensions. |
| JBG-12 | Profiles and extensions (§7.4.12–15) | Type 52 syntactic validation; type 62 supported extensions including color extension where required by T.88 08/2018; unsupported/reserved IDs rejected rather than silently skipped. |
| JBG-13 | PDF embedding / globals | Headerless page stream + shared globals, global-reference ordering, reuse across pages, DecodeParms reference resolution and malformed global handling. Compare with independent PDF renderer. |
| JBG-14 | Limits | Input, output, width, height, bitmap bytes, symbols, text instances, segment count/size, references, Huffman tables, arithmetic contexts, page/stripe growth, globals and work budget. Test exact limit and one over. |
| JBG-15 | Recovery/error contract | Strict malformed vectors fail; only specifically permitted compatibility repairs succeed and emit typed diagnostics. No zero page or partial-page success on ordinary error. |

El soporte del segmento de paleta tipo 54 (T.88 Amendment 3, §7.4.16) se
verifica por separado: espacios RGB/sRGB/Adobe RGB, componentes de 8/16/32
bits, longitudes exactas, flags reservados, truncamiento y presupuesto de
trabajo. Su presencia no implica soporte de `COLEXTFLAG`, IDs T.45 ni
composición de páginas en color, que siguen pendientes dentro de JBG-12.

## CCITT — matriz de pruebas de conformidad

| ID | Requisito PDF/T.4/T.6 | Casos obligatorios y oráculo |
|---|---|---|
| CCF-01 | Group 3 1D | Complete white/black terminating and makeup tables, long runs, zero runs, alternating colors, EOL/EOB, byte alignment, row count and trailing bits. Compare expected row pixels. |
| CCF-02 | Group 3 2D | Pass, horizontal, vertical offsets ±0–3, reference-line changes, mixed 1D/2D tags and K cadence, EOL/EOB, malformed modes. Compare exact rows. |
| CCF-03 | Group 4 | Pass/horizontal/vertical coding, reference rows, EOFB, row termination, all-black/all-white and mixed rows. No copying or padding compressed input. |
| CCF-04 | PDF DecodeParms | K, Columns, Rows, EndOfLine, EncodedByteAlign, EndOfBlock, BlackIs1 and DamagedRowsBeforeError valid/missing/wrong type/out-of-range. Invalid values error, not clamp. |
| CCF-05 | Bounds | Checked row-stride/height multiplication, output/intermediate budget, dimensions, input exhaustion and damaged-row budget. Exact boundary and one over. |
| CCF-06 | Filter composition | CCITT as one filter and in filter arrays, correct DecodeParms index, output polarity/packing preserved. |

## Oráculos y ejecución

- Normativa principal: ITU-T T.88 08/2018 y PDF Reference 1.7; para CCITT,
  referencias citadas por PDF Reference (T.4/T.6) y los parámetros PDF.
- Oráculos independientes: `pdftoppm`/Poppler para páginas PDF de conformidad;
  un decoder Rust independiente solo después de verificar su fuente, cobertura,
  licencia y seguridad de límites. Comparar bytes de bitmap después de
  normalizar stride/polaridad según contrato.
- Fase RED inicial implementada en tests unitarios: API-01/02/03 y casos de
  segmento reservado/truncado; resultado esperado es fallo actual. Los fixtures
  T.88 de cada fila se integran junto con su codec antes de empezar ese
  incremento y nunca se reemplazan por datos aleatorios con `is_ok() || is_err()`.
- No se acepta `cargo test` global verde como sustituto de la matriz; cada fila
  conserva su test, oráculo y evidencia de ejecución.
