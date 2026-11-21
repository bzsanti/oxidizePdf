# Plan TDD — decodificación completa y acotada de JBIG2 y CCITT (#882)

Issue: #882 — Support bounded CCITT and JBIG2 stream decoding — https://github.com/bzsanti/oxidizePdf/issues/882

## Handoff de cierre — 2026-11-21 00:08 UTC

**Estado:** trabajo incompleto; ejecución sigue autorizada. Vibeduck revisión 23:
`ccitt-conformance` y `jbig2-conformance` están `in_progress`, y
`full-suite-closeout` está `pending`. No marcar #882 como terminado.

**Primera tarea de la próxima sesión — petición explícita del usuario:** auditar
el repositorio para localizar material generado por el agente que se haya
añadido sin autorización explícita y retirar lo confirmado como innecesario o
no deseado. Revisar la procedencia en los cambios/commits recientes y el diff
completo; conservar modificaciones del usuario y evidencia todavía necesaria.
No se ejecutó esta auditoría durante el cierre actual. Al terminar, resumir qué
se encontró y qué se borró antes de retomar #882.

- Cierre en rama `develop`, con commits locales sin push; el worktree queda
  limpio. Incluye `e697fa84`
  (decodificación acotada JBIG2/CCITT), `f28b5ed6` (contratos Flate),
  `e519def3` (presupuestos de filtros/vectores CCITT), `a3e714a0` (evidencia
  diferencial temporal) y el commit que contiene este handoff.
- Esta sesión no cambió código. Retiró trazas de depuración temporales y
  añadió evidencia al informe y al handoff; `git diff --check` pasó. El
  handoff quedó guardado y el worktree estaba limpio al cierre.
- Se construyó en `/tmp/jbig2dec-master` el decoder de referencia Artifex con
  `make -f Makefile.unix -j2`. En `codeStreamTest1_TT1.jb2`, el software de
  muestra genera el BMP esperado, mientras `jbig2dec` advierte seis instancias
  frente a cinco declaradas y el decoder bounded agota el flujo. La tabla
  `[1, 1, 0]` sigue alineada con T.88 §7.4.3.1.7/B.3; no repetir una corrección
  especulativa de esa tabla sin resolver primero el desacuerdo.
- Barrido temporal del corpus: `F01_200_TT9/TT10` son rechazados por faltar
  EOF en la entrada standalone; `codeStreamTest1_TT2` falla en el run CCITT;
  `TT3/TT4/TT5/TT7`, `codeStreamTest2_TT6` y `codeStreamTest3_TT8` fallan con
  longitud de exportación fuera de rango. Son pistas para depurar, no brechas
  confirmadas hasta triangularlas con T.88 y una salida independiente.
- El harness temporal se ejecutó con
  `cargo run --quiet --manifest-path /tmp/issue882-differential/Cargo.toml`;
  no produjo una matriz de conformidad aprobada. No se ejecutó la suite
  completa.

**Próxima acción:** investigar primero `codeStreamTest1_TT2` desde el segmento
que invoca CCITT y comparar parámetros/codestream con `jbig2dec` y el software
de muestra. Después aislar la lectura de export runs que devuelve valores
negativos en TT3–TT8. Mantener corpus, fuentes y salidas solo en `/tmp`; no
copiar fixtures al repo sin verificar la licencia de los datos.

**Procesos y limpieza:** no quedaron procesos de `issue882`, `jbig2dec` ni
`cargo run` activos. El inventario inspeccionó 26 rutas concretas de `/tmp`
creadas o usadas para este trabajo (corpus y ZIPs T.88/CCITT, harness y su
`target`, fuente y build de `jbig2dec`, y BMP/PNG/PBM de referencia):
1,106,264,665 bytes en total; todas tenían mtime entre 2026-11-18 y
2026-11-20, posteriores al cutoff de cinco días (2026-11-15 23:52 UTC), y
las pruebas/datos continúan siendo evidencia requerida. Se preservaron todas;
0 archivos/directorios borrados, 0 bytes recuperados. No se inspeccionó ni
limpió `/tmp` de forma global. `cargo-sweep 0.8.0`:
`cargo sweep --dry-run --time 5 /home/santi/repos/BelowZero/oxidizePdf/oxidize-pdf`
indicó que no limpiaría nada de `target`; la ejecución correspondiente con
`cargo sweep --time 5 ...` tampoco retiró artefactos.

Este handoff actualiza el anterior del 2026-11-20; el de 2026-11-19 queda como
histórico. No se reconciliaron los handoffs de otras issues ni el historial
completo del repositorio. No hay peticiones externas pendientes; el plan
Vibeduck #882 permanece activo.

Estado: ejecución autorizada por el usuario y en curso. La auditoría, el
contrato TDD, las fronteras de arquitectura y las primitivas acotadas están
implementados; JBIG2 y CCITT siguen incompletos. Evidencia:
`docs/reports/2026-11-19-issue-882-coverage-audit.md`; contrato TDD:
`docs/reports/2026-11-19-issue-882-test-contract.md`. El objetivo
amplía la issue: cubrir las funciones normativas de decodificación JBIG2 para
evitar errores por características del estándar aún no implementadas, además
de añadir límites de recursos. No se limita a envolver el soporte existente.
No incluye codificadores.

## Handoff previo — 2026-11-20 (histórico)

Se reanudó la rama `develop` en el mismo worktree, sin commit. Los contratos
válidos de página estaban fallando porque sus fixtures no incluían un segmento
End-of-Page o no respetaban su identificador/asociación; se completaron esos
fixtures y se conservaron los que ya tenían cierre. Las pruebas heredadas que
aceptaban una página vacía, un segmento reservado o datos truncados ahora
esperan rechazo. El router histórico también rechaza End-of-Stripe para una
página inexistente.

Evidencia en el estado actual:

- `cargo fmt --all -- --check` y `git diff --check` — pasaron tras añadir el parser de paletas.
- `cargo test --offline -p oxidize-pdf --features compression --lib colour_palette -- --nocapture` — 3/3 pasó; incluye precisión 8/16/32, flags extendidos, truncamiento, longitud inconsistente, flags reservados, límite de trabajo y enrutamiento de tipo 54.
- `cargo test --offline -p oxidize-pdf --features compression --test issue_882_jbig2_contracts` — 30/30 pasó tras la integración de tipo 54.
- `cargo test --offline -p oxidize-pdf --features compression --lib parser::filter_impls::ccitt -- --nocapture` — 42/42 pasó.
- `cargo test --offline -p oxidize-pdf --features compression --lib` — 6852 pasó, 0 falló, 3 ignoradas.
- Las pruebas JBIG2 focalizadas se ejecutaron; la prueba de presupuesto se ajustó para contar el End-of-Page requerido. El suite completo de `--lib` incluye esa corrección.

La matriz de cobertura se reconcilió en `docs/reports/2026-11-19-issue-882-coverage-audit.md`.
Los segmentos de refinamiento genérico 40/42/43 ya están conectados al decoder
acotado: se cubren selección de bitmap de página/intermedio, templates 0/1,
TPGRON, asociación a página y errores de operador/reference metadata. JBG-04
sigue parcial hasta añadir vectores normativos/diferenciales exhaustivos y
probar interacción con stripes. El tipo 54 Colour palette (T.88 Amd.3, §7.3 y
§7.4.16) ya se parsea y retiene con presupuesto, espacios RGB/sRGB/Adobe RGB y
componentes de 8/16/32 bits; aún faltan la referencia desde regiones, color
T.45, las secciones de color y composición transparente. CCITT/JBIG2 todavía
requieren corpus diferencial amplio.

### Revisión QR y correcciones — 2026-11-20

Se corrigieron los hallazgos del QR: LZW exige EOD y valida `EarlyChange`
estrictamente; las rutas MQ acotadas comprueban terminación; las referencias a
paletas desde regiones aún no soportadas se rechazan; las muestras de paleta
usan arrays fijos; se movieron globals y tests fuera del archivo grande; y el
presupuesto/errores compartidos ya no dependen conceptualmente de JBIG2. También
se retiraron métodos legacy muertos y se corrigió un `clone` de array en el
test de contrato.

Validación de esta pasada: `cargo fmt --all`, `cargo check --offline -p
oxidize-pdf --all-targets --features compression`, `cargo clippy --offline -p
oxidize-pdf --all-targets --features compression -- -D warnings` y
`git diff --check` pasaron. No se ejecutaron tests en esta pasada. La cobertura
normativa/diferencial completa sigue pendiente.

Continuación: la API bounded ahora valida `DecodeParms` antes del dispatch:
acepta diccionario para un filtro, arrays de la longitud exacta con entradas
diccionario/null, o null; rechaza tipos incorrectos, referencias aún sin
resolver y desajustes de longitud en vez de tratarlos como parámetros ausentes.
La misma validación estática (`cargo check` de todos los targets, Clippy con
`-D warnings` y `git diff --check`) pasó sin ejecutar tests.

Continuación: ASCII85 y RunLength en la ruta acotada ahora requieren sus
marcadores EOD y rechazan truncamiento al final de la entrada. Verificados con
`cargo fmt --all`, `cargo check --all-targets`, Clippy con `-D warnings` y
`git diff --check`; no se ejecutaron tests.

### QR — 2026-11-20

El QR encontró y corrigió: validación de `DecodeParms` ubicada inicialmente en
la ruta legacy en lugar de la bounded; índices de presupuesto dependientes del
orden implícito de `LimitKind`; y dependencia de producción desde el decoder
JBIG2 hacia el dispatcher PDF. La validación bounded también cubre los filtros
de `/JBIG2Globals`; el adaptador PDF los decodifica y pasa bytes al motor, que
ya no conoce el dispatcher. Dos tests de no-panic ahora comprueban esa propiedad
con una aserción, y los tests de globals llaman directamente al helper productivo.

Revisión independiente de corrección/seguridad y mantenibilidad confirmó el
cierre de esos hallazgos. `Kripteia analyze`: 96/100, 505 tests en 26 archivos;
`Kripteia security`: sin problemas reportados. El análisis conserva alertas
heurísticas en tests antiguos de CCITT/JBIG2, incluidas dos pruebas de
construcción y aserciones de éxito en vectores genéricos. `cargo fmt`,
`cargo check --all-targets`, Clippy con `-D warnings` y `git diff --check`
pasaron. No se ejecutaron tests, así que el comportamiento en runtime sigue
pendiente de ejecución; la cobertura normativa/diferencial también sigue
pendiente. El worktree continúa sin commit.

### Continuación CCITT Group 4 — 2026-11-20

Se amplió `group4_matches_independent_encoder_and_decoder_for_row_patterns`
con vectores trazados a T.6 §§2.2.1, 2.2.3, Tabla 1 y 2.4.1.1: pass,
horizontal, V(0), VR/VL(1..3), líneas de referencia sucesivas, EOFB y patrones
blancos, negros, alternados y mixtos. El encoder `fax` genera cada stream; el
decoder `fax` debe reconstruir las filas fuente y `ccitt_bounded` debe entregar
las mismas muestras empaquetadas. El primer desacuerdo fue una expectativa de
polaridad: el fixture usa 1 = negro y requiere `BlackIs1 = true`; no fue un
fallo del decoder.

Los 11 streams codificados y las filas fuente quedaron congelados en
`oxidize-pdf-core/tests/fixtures/issue882/ccitt-t6-group4.json`; SHA-256
`f18d8077ddd9454e4131eee593846f9febdd32a847d7f3c58ed6507f8961f3a1`. La
prueba también vuelve a codificar los píxeles con `fax` para detectar cambios
del encoder, comprueba el round-trip con el decoder independiente `fax` y
compara los bytes de salida exactos de `ccitt_bounded`.

Evidencia del corpus de vectores: las cuatro pruebas bounded de CCITT pasaron;
el fixture congelado pasó su comparación exacta. Se descargó para análisis
temporal `libtiff/test/images/testfax4.tiff` (SHA-256
`42df253cef26450582d4810ff237cb1a1725cce9a27afb50ea89aa42b3e172b9`) y su
referencia `test/refs/o-testfax4.tiff` (SHA-256
`e0c4d51726bb2b521820a491a809b022ee415a617b26f4eebd7b4e1dd4012461`). El
decoder `fax` coincide píxel a píxel con la referencia LZW de LibTIFF. Se
confirmó que los pares horizontales 0+0 y las transiciones repetidas en x=0
forman parte del estado de referencia. El decoder reconstruía ese estado desde
el raster y perdía las transiciones duplicadas; ahora conserva las transiciones
emitidas al decodificar los códigos. El TIFF completo (2453×3369) coincide
byte a byte con ambos decoders de referencia. Se añadió una regresión sintética
pequeña para el Pass inicial con transiciones 0+0. El harness temporal se retiró;
muestra y referencia siguen solo en `/tmp`, sin licencia acreditada para
copiarlas al repo.

### Continuación CCITT Group 3 — 2026-11-20

Se añadieron vectores sintéticos para Group 3 1D (runs blanco 3 / negro 2 /
blanco 3) y Group 3 mixto 1D→2D (referencia 1D seguida por dos V(-1) y V(0)).
Las pruebas de cadence inválida y rechazo de 2D en la primera fila permanecen.
Validación focal: ocho pruebas `ccitt_bounded::tests` pasan; `cargo fmt
--check` y `git diff --check` pasan.

Group 4 continúa parcial por falta de corpus diferencial amplio. Group 3 1D/2D
y JBIG2 también mantienen cobertura normativa/diferencial pendiente.

### Continuación CCITT y estado de implementación — 2026-11-20

T.4 permite una longitud variable de ceros de relleno antes del EOL (§4.1.3);
se retiró el rechazo artificial tras 18 ceros. El cálculo conservador de trabajo
ahora reserva hasta ocho pasos de escaneo por byte. Se añadieron pruebas para
24 ceros de relleno, alineación `EncodedByteAlign` entre filas y el RTC mixed-
mode de seis palabras EOL+tag (§4.2.4). El vector Group 3 1D completo, incluido
RTC, se compara también píxel a píxel con el decoder independiente `fax`.
Validación focal actual: `cargo test --offline --jobs 1 -p oxidize-pdf
--features compression --lib ccitt_bounded::tests` — 11/11; `cargo fmt --all
-- --check` y `git diff --check` pasan. La matriz se actualizó, pero CCITT sigue
parcial mientras falte un corpus diferencial más amplio.

Los cambios anteriores de #882 se registraron en `e697fa84` y `f28b5ed6`. La
suite completa no tiene resultado de cierre todavía.

La verificación adicional de JBIG2 encontró que `decode_bounded_byte_filter`
convertía límites de allocation/work de Flate en datos inválidos al agregar
contexto PDF. La conversión de mensajes se movió al dispatcher PDF; la ruta
compartida de `JBIG2Globals` mantiene el error `ResourceLimit` original. Pasan
las dos regresiones, `issue_637_flate_errors_test` (18/18), pruebas internas
JBIG2 bounded (22/22), contratos públicos (30/30) y CCITT focal (11/11). Sigue
pendiente el corpus normativo/diferencial amplio y la suite completa.

### Vector temporal CCITT Group 3 — 2026-11-20

Se comparó la ruta PDF bounded con el strip Group 3 de `libtiffpic/g3test.tif`
(1728 × 1103, T4Options 0). El strip FillOrder 2 fue invertido por byte y
`libtiff` produjo la referencia de 238248 bytes MSB-first. Con `K=0`,
`EndOfLine=true`, `EndOfBlock=false`, `Rows=1103` y `BlackIs1=true`, el decoder
bounded entregó exactamente los mismos bytes. TIFF SHA-256:
`d5b2e1a17338133aa95cb8a16d82a171f5b50f7b9ae1a51ab06227dc3daa81d5`; referencia
temporal SHA-256:
`d0dabd76bd9147f1e225b7d99242abff278b393b9c8bddf7bf514f633a8d57db`. Todo el
material se mantuvo en `/tmp`, sin incorporarlo al repo por licencia no
verificada.

## Handoff de sesión — 2026-11-19 (histórico)

Rama `develop`, HEAD `83faabd3` (`Merge pull request #883 from
bzsanti/release/5.6.1`). El worktree queda sin commit y con cambios de esta
implementación de #882. La autorización quedó sincronizada en Vibeduck;
revisión 16: auditoría, contrato, arquitectura y primitivas completadas;
`implement-jbig2` y `implement-ccitt` en curso; integración pública y cierre de
conformidad pendientes.

Implementación presente en el worktree: presupuesto compartido por la cadena
de filtros; decodificación acotada de Flate, LZW, ASCII, predictores, CCITT y
JBIG2; CCITT estricto sin fallback de 2D a 1D; validación de framing y cierre
de páginas JBIG2; globals indirectos resueltos desde `/DecodeParms`; páginas
estriadas de altura desconocida y salida standalone multipágina ordenada por
número de página. La prueba focalizada
`standalone_decodes_multiple_pages_in_page_number_order` pasa.

Esto **no** completa T.88: siguen ausentes el tipo de segmento 54/paletas
T.45 y las secciones de color de texto, generic refinement region (40/42/43),
auxiliary page buffers y validaciones de límites entre regiones/stripes. La
salida de color todavía no está integrada. CCITT carece aún de corpus completo
y comparación diferencial. La tabla de cobertura conserva filas pendientes y
debe reconciliarse al continuar; no declarar la implementación completa ni
cerrar `implement-jbig2`, `implement-ccitt` o `conformance-close` antes de
resolverlas con pruebas.

Evidencia reciente de validación (2026-11-19):

- `cargo check --offline -p oxidize-pdf --features compression --lib --message-format short` — pasó antes de los últimos cambios de estado de página.
- `cargo fmt --all -- --check` — pasó tras formatear los fixtures corregidos.
- `cargo test --offline -p oxidize-pdf --features compression --lib standalone_decodes_multiple_pages_in_page_number_order -- --nocapture` — 1 pasó; 6854 filtradas.
- Antes de añadir el control de cierre/multipágina: CCITT unitarias 39/39, `ccitt_bounded` 3/3, JBIG2 bounded 9/9, PageBuffer 27/27, contratos JBIG2 29/29 y resolución de globals indirectos 1/1.
- La suite completa de `--lib` ejecutada antes de los cambios recientes tuvo 6835 éxitos y 16 fallos. Incluía pruebas heredadas que aceptaban datos corruptos, fixtures Page Information de 20 bytes, expectativas de éxito parcial y una regresión de presupuesto de cadena. Algunas expectativas se corrigieron después; **la suite completa no se ha repetido** y el resultado no debe presentarse como verde.
- La compilación de tests avisa que `decode_file`, `decode_embedded_stream` y `decode_segments` del router heredado no se usan.

Siguiente acción reproducible: leer este handoff y la matriz; ejecutar las
pruebas afectadas de `jbig2.rs`, corregir deliberadamente las restantes
expectativas antiguas, repetir `issue_882_jbig2_contracts`, CCITT y los tests
bounded; luego actualizar la matriz con los segmentos, modos y parámetros que
continúen pendientes. No lanzar la suite total hasta resolver las expectativas
heredadas, y no convertir resultados anteriores en evidencia de la revisión
actual.

Limpieza al cerrar: `cargo-sweep 0.8.0`; vista previa y ejecución de
`cargo sweep --time 5 /home/santi/repos/BelowZero/oxidizePdf/oxidize-pdf`
informaron que no había artefactos vencidos en el `target/` del workspace. Se
preservaron `/tmp/issue882-target` (~5.0 GiB) y
`/tmp/oxidize-jbig2-full` (~5.1 GiB): están fuera del workspace y su contenido
no se consideró claramente descartable. No había procesos `cargo test/check`
activos al cierre. No se hizo commit, staging, push ni cambio de rama.

## Decisión de alcance

Implementar cobertura completa de decodificación JBIG2 basada en ITU-T T.88
(08/2018), idéntica a ISO/IEC 14492:2019, incluyendo las extensiones normativas
incorporadas de plantillas adaptativas y color cuando corresponda. Para el
filtro JBIG2Decode de PDF, respetar además el contrato PDF de imagen monocroma.
Implementar también CCITT Group 3 1D/2D y Group 4 con parámetros PDF. La auditoría inicial
contrastará las funciones de decodificación normativas con el código, pruebas,
fixtures y dependencias existentes. Ningún segmento, modo o característica
cuenta como soportada si se ignora silenciosamente, se recupera como salida
parcial sin declararlo o carece de evidencia.

Referencias normativas y técnicas:

- ITU-T T.88 (08/2018), estado y relación con ISO/IEC 14492:2019:
  https://www.itu.int/ITU-T/recommendations/rec.aspx?id=13688
- Tabla de contenido de la edición vigente T.88 (08/2018):
  https://www.itu.int/dms_pubrec/itu-t/rec/t/T-REC-T.88-201808-I%21%21TOC-HTM-E.htm
- Tabla de contenido de T.88 (estructura de cláusulas):
  https://www.itu.int/dms_pubrec/itu-t/rec/t/T-REC-T.88-200002-S%21%21TOC-HTM-E.htm
- ITU-T T.89, perfiles y pruebas de conformidad complementarias:
  https://www.itu.int/rec/T-REC-T.89-200109-I/en
- Amendment 3 de T.88: extensión de codificación a color, incorporada en la
  edición vigente según el historial de ITU-T:
  https://www.itu.int/ITU-T/recommendations/rec.aspx?lang=en&rec=11312
- Adobe PDF Reference 1.7, filtros, parámetros y semántica PDF:
  https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf

T.89 y los corpus reales son evidencia complementaria, no sustitutos de la
cobertura normativa general de T.88. El contrato cubre el decodificador; no
pretende implementar el diseño/codificación de imágenes. El formato de salida
debe representar las extensiones de color de T.88 sin perderlas; la salida
monocroma de JBIG2Decode se valida aparte según PDF.

## Diagnóstico inicial del checkout

En `develop`, `decode_stream_with_limit` rechaza CCITT y JBIG2 por no tener
decodificadores acotados. Ya existen implementaciones no acotadas en
`parser/filter_impls/ccitt.rs` y `parser/filter_impls/jbig2.rs`, pero requieren
caracterización normativa antes de reutilizarse. En particular:

- CCITT Group 3 2D cae actualmente a la ruta 1D.
- JBIG2 ignora tipos de segmento desconocidos y en algunos fallos de parsing o
  procesamiento sigue adelante o finaliza con lo que haya decodificado.
- El decodificador JBIG2 soporta globals en su estructura interna, pero la
  integración PDF debe resolver referencias indirectas, decodificar y limitar
  el stream global correctamente.
- Hay límites existentes de segmento y bitmap, pero no se ha demostrado que
  cubran el presupuesto completo ni todas las asignaciones intermedias.

Estos puntos son hallazgos preliminares, no un inventario exhaustivo. La fase
1 debe comprobarlos sobre el HEAD de implementación y completar la matriz.

## Fase 1 — Inventario de cobertura y arquitectura actual

Crear una matriz finita requisito → implementación → prueba → estado. Revisar
las cláusulas de decodificación T.88 y los requisitos de los filtros PDF:

- Contenedor JBIG2: cabeceras, organizaciones secuencial/aleatoria, longitudes
  conocidas/indeterminadas, referencias, asociaciones, páginas, stripes y
  terminadores.
- Todos los tipos normativos de segmento necesarios para las funciones de
  imagen: diccionarios de símbolos, regiones de texto, patrones, halftone,
  regiones genéricas, refinamiento, información de página y composición.
- Variantes Huffman, aritméticas y MMR, tablas/contextos y todas las
  combinaciones de parámetros normativamente válidas.
- Globals JBIG2: resolución de referencias PDF, decodificación del stream,
  dependencias, reutilización y límites.
- CCITT Group 3 1D/2D y Group 4: códigos/modos de línea, EOL, alineación,
  terminación, `BlackIs1`, `Columns`, `Rows`, `DamagedRowsBeforeError` y
  recuperación permitida por la especificación.
- Contratos de error: diferenciar recuperación expresamente permitida de
  truncamiento, referencias inválidas, datos malformados y soporte ausente.

Registrar cada fila como `pendiente`, `incompleta` o `demostrada`, con referencias
de pruebas y archivos. No marcar soporte a partir de comentarios, logs,
existencia de una función o corpus habitual. El corpus práctico ayuda a
descubrir fallos, pero no demuestra cobertura de todo T.88.

La auditoría incluirá además el despacho de los demás filtros de imagen PDF
(DCT/JPEG, JPX/JPEG 2000 y los formatos presentes en el proyecto) para detectar
brechas relevantes. Cualquier brecha normativa adicional se registra y se
clasifica en la matriz como parte necesaria del objetivo o como hallazgo
separado con evidencia y consecuencia; no se declarará cobertura completa del
estándar de imágenes PDF sin resolver esa clasificación.

## Fase 2 — Contrato acotado y pruebas RED

Fijar el contrato de la API antes de cambiar codecs. Una decodificación
acotada debe devolver la salida íntegra dentro del presupuesto o fallar con un
error explícito. Nunca debe escapar a una ruta no acotada ni informar éxito con
una salida parcial inadvertida.

Los límites deben propagarse por entrada, salida, dimensiones, memoria
intermedia, cantidad/longitud de segmentos, globals, referencias, símbolos,
contextos y complejidad de composición. Validar enteros y tamaños antes de
reservar memoria; contemplar que una entrada compacta produzca estructuras
intermedias grandes. Las pruebas de límite deben ser discriminantes y comprobar
la ruta de asignación, no solo el tamaño final del `Vec`.

Añadir primero pruebas RED para:

1. Un vector positivo por cada tipo de segmento, modo de codificación y
   parámetro aplicable de la matriz, aislando la función probada.
2. Combinaciones JBIG2: referencias y diccionarios compartidos, múltiples
   páginas, stripes, composición y streams con `JBIG2Globals`.
3. Salidas CCITT distintas para Group 3 1D, Group 3 2D y Group 4, incluidos
   tamaños y parámetros de imagen.
4. Filtros solos y cadenas de filtros en el orden PDF correcto, con parámetros
   asociados al filtro que corresponda.
5. Entrada vacía cuando sea válida, truncamiento en cada frontera estructural,
   longitudes inconsistentes, overflow, referencias inexistentes, parámetros
   inválidos, segmento/modo no soportado y datos malformados.
6. Límites excedidos en salida, ancho/alto, área, memoria intermedia, cantidad
   y tamaño de segmentos, globals, referencias y estructuras de símbolos.
7. Recuperación normativa permitida, probada por separado de fallas que deben
   producir error; el resultado de recuperación debe ser explícito.
8. Comparaciones diferenciales contra implementaciones independientes y
   vectores de conformidad disponibles, sin calcular los oráculos con el código
   bajo prueba.

Fixtures pequeños sintéticos validan fronteras y parámetros; vectores de
conformidad validan el codec; corpus de PDFs reales valida integración. Cada
fixture tendrá origen/licencia, checksum, requisito que cubre y salida esperada.

## Fase 3 — Diseño SOLID con fronteras testeables

Separar responsabilidades que la matriz exige probar de forma independiente:

- Parser de contenedor: framing JBIG2 y validación estructural.
- Gestor de segmentos/páginas: dependencias, referencias, estados y orden.
- Codificadores de entropía: lectores Huffman, aritmético y MMR con contratos
  uniformes de agotamiento y presupuesto.
- Decodificadores de segmentos: símbolo, texto, patrón, halftone, genérico,
  refinamiento y restantes cláusulas requeridas.
- Compositor: páginas, stripes, regiones, operadores de combinación y
  dimensiones validadas.
- Resolutor PDF: `DecodeParms`, referencias indirectas y `JBIG2Globals`.
- Contexto de presupuesto: límites y contabilidad compartidos, sin permitir que
  una etapa los reinicie o ignore.

Aplicación concreta de SOLID:

- **SRP:** cada componente posee una responsabilidad que puede probarse por
  separado; no concentrar parsing, codec, composición y presupuestos en una
  sola función/objeto.
- **OCP:** añadir segmentos/modos no debe requerir debilitar validaciones ni
  modificar la política global de recursos.
- **LSP:** todos los codecs y variantes mantienen los mismos contratos de
  errores, salida y presupuestos.
- **ISP:** interfaces pequeñas para lectura, entropía, presupuesto y emisión de
  píxeles; no una interfaz genérica con métodos irrelevantes.
- **DIP:** orquestación depende de contratos de decodificación; los detalles
  Huffman/aritméticos/MMR y resolución PDF quedan detrás de fronteras explícitas.

No introducir abstracciones sin requisito de matriz que justifique una frontera.
Mantener wrappers de compatibilidad para APIs no acotadas solo si preservan su
semántica y no son utilizables desde la ruta acotada sin pasar presupuesto.

## Fase 4 — Implementación RED → GREEN → REFACTOR

Trabajar en incrementos coherentes y no avanzar dejando una fila de aceptación
sin evidencia:

1. **Presupuesto y primitivas:** lectores de bits, aritmética comprobada,
   errores y asignaciones acotadas. GREEN para overflow, truncamiento y
   agotamiento de recursos.
2. **Contenedor JBIG2:** cabeceras, longitudes, referencias y control de páginas.
   Todo error estructural que invalide el stream debe fallar, no terminar el
   bucle y producir una página aparentemente válida.
3. **Codificadores:** completar Huffman, aritmético y MMR requeridos con vectores
   unitarios y límites.
4. **Segmentos:** implementar cada fila no demostrada de la matriz, con pruebas
   RED previas y positivos/negativos propios. Ningún tipo requerido se ignora.
5. **Globals y composición:** resolver dependencias y componer las salidas de
   acuerdo con T.88/PDF, con límites compartidos y pruebas integrales.
6. **CCITT:** completar 1D, 2D y Group 4; sustituir el fallback 2D→1D por la
   decodificación correcta y validar parámetros/recuperación.
7. **API pública:** integrar dispatch, DecodeParms y cadenas de filtros en
   `decode_stream_with_limit`; propagar presupuesto restante a cada etapa.
8. **Regresión/conformidad:** vectores, corpus, diferencial y casos adversariales
   de recursos; revisión completa de cada fila de la matriz.

En cada incremento conservar el ciclo RED/GREEN/REFACTOR. Un fallo de montaje
no cuenta como fallo funcional. No cambiar oráculos para acomodar la salida de
la implementación.

## Criterios de cierre

- Cada cláusula/fila de decodificación del alcance tiene un test ejecutable y
  evidencia en el estado final del código.
- La matriz no contiene requisitos ignorados, parciales sin declarar o
  pendientes de demostrar.
- JBIG2 y CCITT se decodifican mediante APIs acotadas, incluyendo parámetros,
  globals y cadenas de filtros PDF aplicables.
- Datos inválidos/truncados fallan explícitamente; recuperación existe solo
  donde es normativa y su resultado no se confunde con éxito íntegro.
- Los presupuestos se cumplen durante parsing, decodificación, asignaciones
  intermedias y composición.
- Pruebas unitarias, conformidad, diferencial y regresión se ejecutan y quedan
  referenciadas en el informe de cierre.
- Los hallazgos de otros filtros de imagen quedan resueltos o documentados con
  alcance y consecuencia concretos; no se afirma una cobertura más amplia de la
  que pruebe la matriz.

El cierre de implementación no equivale a merge, publicación o release.

### Handoff adicional — auditoría de texto T.88

La muestra temporal `codeStreamTest1_TT1.jb2` sigue sin cerrar conformidad:
el software de muestra coincide exactamente con el BMP esperado, mientras
`jbig2dec` reporta 6 instancias para 5 declaradas y el decoder bounded agota
el flujo. La tabla ID bounded expande las longitudes `[1, 1, 0]`, consistente
con §7.4.3.1.7 y B.3; no se alteró a partir de un solo oráculo contradictorio.
Mantener `jbig2-conformance` en curso y buscar una muestra positiva con acuerdo
entre norma, decoder independiente y resultado antes de atribuir el fallo a
esta lógica.
