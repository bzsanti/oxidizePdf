# Auditoría de cobertura de decodificación de imágenes (#882)

Fecha de auditoría inicial: 2026-11-19. Conciliación del worktree y pruebas:
2026-11-20. El estado inicial descrito abajo se actualiza con la evidencia de
la sección “Reconciliación 2026-11-20”; la cobertura T.88 completa sigue
pendiente.

## Referencias de cobertura

- ITU-T T.88 (08/2018) es la edición vigente y sustituye ediciones/amendments
  anteriores: https://www.itu.int/ITU-T/recommendations/rec.aspx?id=13688
- Índice de cláusulas de decodificación T.88 (06 Generic Region, Generic
  Refinement, Text, Symbol Dictionary, Halftone, Pattern; 07 Control Decoding
  y sintaxis de segmentos):
  https://www.itu.int/dms_pubrec/itu-t/rec/t/T-REC-T.88-201808-I%21%21TOC-HTM-E.htm
- T.88 define extensiones incorporadas para codificación adaptativa de
  halftone y extensión de color; la página de ITU registra Amd. 3 como
  superseded por la edición vigente:
  https://www.itu.int/ITU-T/recommendations/rec.aspx?lang=en&rec=11312
- El Amendment 3 añade soporte de color a regiones de texto y paletas; es una
  extensión del estándar general y requiere preservar la semántica de color:
  https://www.itu.int/dms_pubrec/itu-t/rec/t/T-REC-T.88-201105-S%21Amd3%21PDF-E&lang=e&type=items
- PDF Reference 1.7 describe `JBIG2Decode` como decodificación de imagen
  monocroma de 1 bit y `JPXDecode` para JPEG 2000:
  https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf

## Matriz JBIG2 a nivel de segmento

Los nombres y tipos se cotejaron con la tabla 2 de T.88. “Parcial” significa
que hay una ruta de código, pero existe una característica normativa omitida o
no hay evidencia de conformidad suficiente.

| Tipo(s) | Segmento T.88 | Estado en `jbig2.rs` | Brecha observada / evidencia |
|---|---|---|---|
| 0 | Symbol dictionary | Parcial | Ruta acotada aritmética/Huffman, retención de contextos y tablas personalizadas implementadas; siguen pendientes combinaciones y vectores exhaustivos de T.88. `jbig2/bounded/regions.rs`, `symbol_dict/bounded.rs`. |
| 4, 6, 7 | Intermediate/immediate/lossless text region | Parcial | Rutas acotadas aritmética/Huffman y colocación de símbolos; refinamiento de texto y vectores completos siguen pendientes. `text_region/bounded.rs`. |
| 16 | Pattern dictionary | Parcial | Rutas acotadas MMR/aritmética; falta la cobertura exhaustiva de plantillas, límites y vectores normativos. `halftone_region/` y `jbig2/bounded/regions.rs`. |
| 20, 22, 23 | Intermediate/immediate/lossless halftone | Parcial | Ruta acotada y presupuesto compartido presentes; variantes normativas y corpus diferencial siguen pendientes. `halftone_region/`. |
| 36, 38, 39 | Intermediate/immediate/lossless generic region | Parcial | Rutas acotadas MMR/aritmética, adaptive pixels validados y framing de longitud indeterminada; faltan combinaciones y conformidad exhaustiva. `generic_bounded.rs`, `jbig2/bounded.rs`. |
| 40, 42, 43 | Intermediate/immediate/lossless generic refinement region | Parcial | Integrados con selección de referencia de página/intermediate, comprobación de metadata, templates 0/1 y TPGRON; faltan vectores normativos/diferenciales exhaustivos y cobertura de interacción con stripes. `refinement_bounded.rs`, `jbig2/bounded/regions.rs`. |
| 48 | Page information | Parcial | Valida dimensiones/flags y límites; soporta stripes con altura desconocida. No preserva salida de color ni implementa auxiliary page buffers. `jbig2/bounded.rs`, `page_buffer.rs`. |
| 49 | End of page | Parcial | Exige carga cero, asociación válida y cierre único; la salida standalone ordena páginas. La validación de todos los órdenes por página y stripes sigue pendiente. `jbig2/bounded.rs::strict_segment`. |
| 50 | End of stripe | Parcial | Valida carga, orden, tamaño y límites de crecimiento; falta probar interacciones de regiones para todos los tipos. `jbig2/bounded.rs::strict_segment`. |
| 51 | End of file | Parcial | Valida asociación global, carga cero, cierre previo de páginas y ausencia de bytes posteriores; falta evidencia normativa exhaustiva. `jbig2/bounded.rs`. |
| 52 | Profiles | Parcial | Parsing, asociación, membresía y límites de trabajo implementados; falta el corpus de perfiles completo. `jbig2/bounded.rs::process_profiles`. |
| 53 | Tables / user-defined Huffman tables | Parcial | Parsing acotado y uso/validación de tablas personalizadas implementados; falta conformidad exhaustiva de valores y casos límite. `huffman_bounded.rs`, `jbig2/bounded.rs`. |
| 62 | Extension | Parcial | Comentarios T.88 validados y extensiones necesarias desconocidas rechazadas; la extensión de color no está implementada. `jbig2/bounded.rs::process_extension`. |

La ruta acotada hace dispatch explícito y rechaza tipos sin implementación,
framing truncado y páginas incompletas; no sintetiza `[0]` como imagen. El
router histórico no acotado sigue siendo una superficie distinta y no cuenta
como evidencia de conformidad de la ruta estricta.

## Matriz de otros requisitos JBIG2

| Requisito | Estado | Evidencia y siguiente verificación |
|---|---|---|
| Organización secuencial/aleatoria | Parcial | Ambas organizaciones standalone implementadas y validadas con contratos; falta el corpus T.88 completo y demostrar todos los casos de framing. `jbig2/bounded.rs::random_access_segments`. |
| Referencias y dependencias | Parcial | Existencia, orden, asociación y retención se validan; los tipos de referencia permitidos dependen del codec implementado. Las referencias a paletas desde regiones de color aún no soportadas se rechazan; falta cobertura de conformidad completa. `jbig2/bounded.rs::validate_segment_header`. |
| Globals PDF | Parcial | Streams globales directos e indirectos se resuelven/decodifican dentro del presupuesto común; ampliar corpus de reutilización y semántica de interacciones entre streams. `jbig2/bounded.rs::load_globals`, `parser/document.rs::resolve_jbig2_globals`. |
| Huffman estándar | Presente con cobertura pendiente | `huffman.rs` declara B.1–B.15; verificar tablas exactas, valores de escape/OOB y vectores. Esto no resuelve user-defined tables ausentes. |
| Aritmética/MQ | Presente con cobertura pendiente | `mq_coder.rs`; los segmentos aritméticos acotados comprueban ahora terminación del decodificador MQ. Sigue pendiente validar la recuperación normativa con corpus diferencial. |
| Refinement | Parcial | Codec acotado integrado en símbolos, texto y segmentos 40/42/43, con presupuesto, templates 0/1 y TPGRON; falta evidencia normativa diferencial exhaustiva y cobertura de stripes. `refinement_bounded.rs`, `symbol_dict/bounded.rs`, `jbig2/bounded/regions.rs`. |
| Límites de recursos | Parcial | Presupuesto acumulado cubre input/output/allocation/work/segmentos/referencias/páginas y filtros de globals; falta auditar cada reserva y agotar los casos exactos/uno-sobre del contrato. `jbig2/budget.rs`, `decode_budget.rs`. |
| Color de T.88 | Parcial | El segmento 54 decodifica y retiene paletas RGB/sRGB/Adobe RGB de precisión 8/16/32 bits bajo presupuesto. Aún faltan paletas integradas en regiones, decodificación T.45 de IDs, secciones de color, COLEXTFLAG y composición con transparencia; esos segmentos de región deben fallar explícitamente. Fuente normativa: T.88 Amendment 3, cláusulas 6.2.7, 6.4.12, 6.8 y 7.4.16. |

## Matriz CCITT

| Requisito | Estado | Evidencia |
|---|---|---|
| Group 3 1D | Parcial | El decoder estricto usa tablas T.4, limita dimensiones/output/scratch y valida tipos de parámetros. Vectores deterministas cubren patrón blanco 3 / negro 2 / blanco 3 con RTC y comparación píxel a píxel contra `fax`, relleno variable de 24 ceros antes de EOL (T.4 §4.1.3) y `EncodedByteAlign` entre filas. Focal: 11 pruebas CCITT pasan; falta corpus completo y diferencial más amplio. `ccitt_bounded.rs::row_1d`, `group3_1d_decodes_alternating_runs`, `group3_accepts_variable_fill_before_eol`, `group3_honors_encoded_byte_alignment_between_rows`. |
| Group 3 2D | Parcial | Implementa modos vertical/pass/horizontal y cadence sin fallback a 1D. Pruebas incluyen secuencia mixta T.4: referencia 1D y segunda fila 2D con dos V(-1) más V(0); cadence inválida y 2D inicial rechazado. RTC de mixed-mode valida seis palabras EOL+tag (T.4 §4.2.4). Faltan corpus T.4 completo y diferencial. `ccitt_bounded.rs::row_2d`, `group3_end_of_block_uses_six_eol_tag_words_for_mixed_mode`, pruebas `group3_2d_*`. |
| Group 4 | Parcial | Corpus congelado de 11 vectores cubre pass, horizontal, V(0), VR/VL(1..3), referencias sucesivas, EOFB y patrones; fixture `tests/fixtures/issue882/ccitt-t6-group4.json`, SHA-256 `f18d8077ddd9454e4131eee593846f9febdd32a847d7f3c58ed6507f8961f3a1`. La prueba temporal con `libtiff/test/images/testfax4.tiff` (SHA-256 `42df253cef26450582d4810ff237cb1a1725cce9a27afb50ea89aa42b3e172b9`, 2453×3369, una strip Group 4) ahora coincide byte a byte con su referencia LZW `test/refs/o-testfax4.tiff` (SHA-256 `e0c4d51726bb2b521820a491a809b022ee415a617b26f4eebd7b4e1dd4012461`) y con el decoder independiente `fax`. La causa era reconstruir transiciones de referencia desde píxeles, lo que perdía transiciones repetidas en x=0; el decoder conserva ahora las transiciones derivadas de códigos 1D/2D. Dos regresiones sintéticas comprueban el Pass inicial seguido por modos horizontal y vertical con aristas duplicadas en x=0. Muestra y referencia siguen solo en `/tmp`: el adjunto 503 del reporte de error de 2013 de Jason Summers no declara licencia; el dominio público de `libtiff-pics` no lo cubre. No se añadió material externo al repo. Falta ampliar corpus diferencial Group 4. `ccitt_bounded.rs::row_2d`. |
| Parámetros y límites | Parcial | La ruta de filtros acotada rechaza tipos/rangos inválidos y comparte contabilidad de output, allocation y work; `DamagedRowsBeforeError` distinto de cero se rechaza explícitamente. El API de compatibilidad antiguo conserva parsing permisivo fuera de la ruta acotada. |

Las pruebas existentes de CCITT comprueban fixtures sintéticos y a veces aceptan
cualquier resultado; por ejemplo, la prueba de entrada vacía contiene un
`is_ok() || is_err()`. Deben reemplazarse por vectores independientes y
oráculos de píxeles.

## Otros filtros de imagen PDF

| Filtro/ruta | Estado | Consecuencia / clasificación |
|---|---|---|
| DCTDecode/JPEG | Parcial por API | `decode_dct` busca SOI/EOI, valida estructura superficial y devuelve los bytes JPEG comprimidos, no muestras decodificadas; extracción preserva JPEG y otro código usa `image` JPEG opcional. Es una diferencia de contrato que requiere decisión según consumidor. `dct.rs` 52–67, 305+; `extract_images.rs` 474+. |
| JPXDecode/JPEG 2000 | Ausente | El enum reconoce `JPXDecode`, pero los dispatchers bounded/unbounded caen en “not implemented”; extracción de imágenes también devuelve `None` para ese filtro. `filters.rs` 134–135, 298–303, 1483–1488; `extract_images.rs` 474–510. |
| PNG/JPEG de extracción | Dependencia opcional | `image` habilita PNG/JPEG bajo feature opcional `external-images`; no es un reemplazo de filtros PDF JPX ni proporciona por sí solo `JBIG2Decode`. `oxidize-pdf-core/Cargo.toml` 105. |

JPX y la semántica DCT de salida de muestras no pertenecen a #882 ni a la
decisión explícita de completar JBIG2 y CCITT. Quedan como brechas independientes
que impiden afirmar que todos los filtros PDF de imagen están completos; no se
atribuyen como bloqueantes de esta implementación sin ampliar su alcance.

## Reconciliación 2026-11-20

La matriz describe las capacidades presentes en el worktree; “parcial” no
equivale a conformidad completa. T.88 Amendment 3 confirma que el segmento 54
es Colour palette (§7.3, §7.4.16); ya se decodifica y conserva la paleta, pero
falta integrarla en regiones y en la salida de página en color. También falta
corpus diferencial exhaustivo para JBIG2/CCITT. La pasada corrigió
expectativas antiguas de error/éxito parcial, cerró fixtures válidos con
End-of-Page e integró refinamiento 40/42/43 con pruebas positivas y negativas.
Evidencia y siguiente acción en
`docs/plans/2026-11-19-issue-882-jbig2-ccitt-complete-decoding-tdd.md`, sección
“Handoff de sesión — 2026-11-20”.

La continuación añadió cobertura CCITT sintética y diferencial para Group 3:
relleno variable antes de EOL, alineación por byte, RTC de modo mixto y un
patrón 1D completo validado contra el decoder independiente `fax`. También se
eliminó el límite artificial de 18 ceros al buscar EOL, permitido por T.4
§4.1.3; el estimador de trabajo ahora contabiliza hasta ocho bits de escaneo
por byte. Verificación focal: `cargo test --offline --jobs 1 -p oxidize-pdf
--features compression --lib ccitt_bounded::tests` (11/11). La suite completa
sigue sin cierre y el estado de conformidad permanece parcial.

También se corrigió un contrato transversal descubierto al repetir la matriz
JBIG2: al añadir prefijos de contexto Flate se convertían los límites de
allocation/work de `JBIG2Globals` en `InvalidData`. La ruta pública PDF conserva
mensajes contextualizados como `FlateDecode`, mientras el decoder compartido
preserva `ResourceLimit` tipado. Verificación: pruebas bounded internas JBIG2
22/22, contratos públicos JBIG2 30/30, CCITT focal 11/11 e `issue_637` Flate
18/18. La suite completa aún está pendiente.

Comparación temporal adicional de Group 3: el strip de `libtiffpic/g3test.tif`
(1728 × 1103, T4Options 0, FillOrder 2; TIFF SHA-256
`d5b2e1a17338133aa95cb8a16d82a171f5b50f7b9ae1a51ab06227dc3daa81d5`) se
extrajo y normalizó a MSB-first en `/tmp`. `libtiff` decodificó la referencia a
238248 bytes empaquetados (SHA-256
`d0dabd76bd9147f1e225b7d99242abff278b393b9c8bddf7bf514f633a8d57db`); la
ruta bounded con `Columns=1728`, `Rows=1103`, `K=0`, `EndOfLine=true`,
`EndOfBlock=false`, `BlackIs1=true` produjo una salida idéntica byte a byte.
Muestra, strip y referencia permanecen fuera del repositorio: no se verificó
una licencia que permita incorporarlos como fixture.

Auditoría T.88 temporal de `codeStreamTest1_TT1.jb2`: el software de muestra
de ITU produce el BMP de referencia exacto (SHA-256
`5c5b7942f62f400ec7a87632ceed2cb40da1e8b909fb4cd175f8f7470fbd575e`), pero
el decoder bounded termina con `End of bitstream data`. Un build temporal del
decoder independiente Artifex `jbig2dec` emite `too many NINSTANCES (6)` para
las 5 declaradas. La lectura bounded de la tabla ID obtiene longitudes
`[1, 1, 0]`, coherentes con la expansión RUNCODE de T.88 §7.4.3.1.7 y con la
construcción canónica B.3; por eso no se cambió esa tabla basándose solo en el
BMP del software de muestra. Caso clasificado como oráculo contradictorio y
pendiente de resolver antes de usarlo para un cambio. Norma, software, datos y
salidas se mantienen en `/tmp`; no se incorporan al repositorio.
