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
| 0 | Symbol dictionary | Parcial | Ruta acotada aritmética/Huffman, retención de contextos y tablas personalizadas implementadas; el fixture Annex H embebido coincide píxel a píxel con `jbig2dec`. Los fixtures `huffman-export-first/second` importan tres símbolos de Annex H (segmentos 0/2), no crean símbolos nuevos y exportan el primero o el segundo mediante runs B.1; la misma región de texto produce dos imágenes distintas que coinciden píxel a píxel con Poppler 24.02.0. `huffman-export-pair-0/1` exportan dos símbolos y renderizan ambos IDs: cada imagen coincide con su caso de símbolo único y con Poppler, lo que verifica el orden Huffman de extremo a extremo. Tres fixtures `arithmetic-export-pair-0/1/2` usan runs IAEX `[0,2,1]` o `[1,2]` generados por el encoder MQ de muestra de ITU 2018, calibrado contra H.2; la ruta pública coincide con Poppler y los dos primeros coinciden además con las imágenes Huffman equivalentes. `arithmetic-new-symbol-pair-0/1` crea dos bitmaps aritméticos nuevos de 1×1 (negro y blanco), los exporta con IAEX `[0,2]` y reproduce las imágenes de Poppler. Una prueba con cuatro bitmaps distintos también verifica la selección a nivel del selector. TT3/TT4/TT5/TT7, TT6 y TT8 no sirven como oráculos positivos sin reparar sus metadatos y runs IAEX. Reparaciones reproducibles de TT3 y TT4 alinean los 448 bytes de la ruta pública, `jbig2dec` y sus BMP del paquete. TT7 reparado coincide con su BMP bajo plantilla extendida, pero `jbig2dec` no implementa 12 AT. Estos oráculos temporales no se incorporan por licencia no verificada; `jbig2dec` avisa de terminación MQ en TT3/TT4. Faltan más clases de altura y refinamiento/aggregación. `jbig2/bounded/regions.rs`, `symbol_dict/bounded.rs`. |
| 4, 6, 7 | Intermediate/immediate/lossless text region | Parcial | Rutas acotadas aritmética/Huffman y colocación de símbolos. Los tipos inmediatos 6/7 componen colores T.45 por instancia con paleta predeterminada o referida; un contrato basado en Annex H comprueba cuatro instancias, una refinada, frente al bitmap de Poppler y las posiciones normativas. El tipo intermedio 4 coloreado se rechaza. Más variantes de refinamiento y vectores normativos/diferenciales completos siguen pendientes. `text_region/bounded.rs`. |
| 16 | Pattern dictionary | Parcial | Rutas acotadas MMR/aritmética. GRAYMAX=65 535 (65 536 patrones) se decodifica por ambas rutas y se somete al presupuesto de trabajo, sin un tope artificial de 16 bits. El diccionario Annex H aislado se contrastó con plantillas aritméticas 0–3: los cuatro raster de página coinciden byte a byte con Poppler y `jbig2dec`. Un diccionario MMR generado con libtiff contiene 16 patrones 4×4 distintos; cada patrón coincide con su fórmula fuente y la página coincide con ambos decodificadores externos. En un diccionario de longitud conocida, omitir EOFB conserva el raster de Poppler; un byte completo posterior se rechaza sin EOFB y se salta cuando EOFB ya terminó el bitmap. Faltan más geometrías, conteos, límites y vectores normativos adicionales. `halftone_region/` y `jbig2/bounded/regions.rs`. |
| 20, 22, 23 | Intermediate/immediate/lossless halftone | Parcial | Ruta acotada y presupuesto compartido presentes. La región lossless tipo 23 de Annex H, aislada con su diccionario de patrones, coincide en 448 bytes con `pdfimages` y respeta los límites de salida 447/448. El mismo flujo como tipo inmediato 22 y con variantes de operador/píxel inicial y grid también coincide, salvo AND con inicial 1 y los casos con skip: el código fuente de Poppler 24.02.0 explica sus divergencias frente a T.88. Un fixture adicional de tipo intermedio 20 alimenta un refinamiento inmediato 42 y reproduce el píxel de Poppler. Uno, dos y tres planos MMR 2×1 coinciden con Poppler y `jbig2dec`; los casos de varios planos verifican reconstrucción XOR de índices 3 y 5. Grids MMR 2×2 y 3×2 comprueban filas distintas; el 3×2 de dos planos comprueba XOR de índices distintos por fila, y sus variantes desplazada, rotada y fraccionaria verifican vectores de colocación. Todos coinciden con ambos decodificadores externos. La ruta rechaza bytes tras el último plano MMR y datos en la variante de cero planos; mutaciones de EOFB en regiones de uno y dos planos se rechazan. Un grid 0×1 con dos patrones y bitplane MMR terminado en EOFB o MQ terminado produce la página predeterminada 2×1; Poppler extrae los mismos samples, aunque advierte bytes extra para EOFB y `jbig2dec` rechaza el ancho cero, por lo que ese caso no cuenta como oráculo diferencial conforme. Faltan más combinaciones de grid/skip, geometrías/índices MMR y oráculos del contenido intermedio. `halftone_region/`. |
| 36, 38, 39 | Intermediate/immediate/lossless generic region | Parcial | Rutas acotadas MMR/aritmética, adaptive pixels validados y framing de longitud indeterminada. Un segmento `EXTTEMPLATE` standalone exige el bit 2 de la cabecera del archivo; el fixture embebido de 12 AT sigue decodificando. La extensión de color en regiones inmediatas 38/39 lee el ID de primer plano, resuelve el conjunto predeterminado y paletas referidas y compone fondo transparente con REPLACE; una región intermedia coloreada 36 conserva el primer plano al refinarse. Faltan combinaciones y conformidad exhaustiva. `generic_bounded.rs`, `jbig2/bounded.rs`. |
| 40, 42, 43 | Intermediate/immediate/lossless generic refinement region | Parcial | Integrados con selección de referencia de página/intermediate, comprobación de metadata, templates 0/1 y TPGRON. La composición inmediata usa el operador del propio refinamiento, y la referencia de página usa su píxel predeterminado fuera del bitmap materializado; un caso TPGRON en la segunda stripe pasa. Faltan vectores normativos/diferenciales exhaustivos y más variantes de stripes. `refinement_bounded.rs`, `jbig2/bounded/regions.rs`. |
| 48 | Page information | Parcial | Valida dimensiones/flags y límites; soporta stripes con altura desconocida. Se exige que sea el primer segmento asociado a cada página en el pase de datos, incluso en organización de acceso aleatorio; regresiones con perfiles y comentarios previos. El bit 7 devuelve una página vacía con cobertura transparente, incluso con píxel predeterminado negro, y contabiliza 5 bytes por píxel de salida. Las regiones genéricas y de texto coloreadas inmediatas se componen con cobertura; las regiones genéricas binarias inmediatas con REPLACE y el refinamiento de genéricos intermedios coloreados también se componen. Se rechaza un operador efectivo distinto de REPLACE en páginas de color, incluido el OR predeterminado de la página con una región binaria OR, porque el renderizador de color no implementa esa composición. Otros tipos y operadores siguen pendientes. El adaptador PDF exige salida binaria. Los buffers auxiliares con bit 5 se consumen o se rechazan si quedan sin usar; faltan las otras variantes de página. `jbig2/bounded.rs`, `page_buffer.rs`. |
| 49 | End of page | Parcial | Exige carga cero, asociación válida y cierre único; la salida standalone ordena páginas. La validación de todos los órdenes por página y stripes sigue pendiente. `jbig2/bounded.rs::strict_segment`. |
| 50 | End of stripe | Parcial | Valida carga, orden, tamaño y límites de crecimiento; falta probar interacciones de regiones para todos los tipos. `jbig2/bounded.rs::strict_segment`. |
| 51 | End of file | Parcial | Valida asociación global, carga cero, cierre previo de páginas y ausencia de bytes posteriores; falta evidencia normativa exhaustiva. `jbig2/bounded.rs`. |
| 52 | Profiles | Parcial | Parsing, asociación, membresía y límites de trabajo implementados; los perfiles de página anteriores a `Page information` se rechazan en archivos secuenciales y de acceso aleatorio, y el orden válido se acepta. Un stream embebido acepta el perfil global número 0 físicamente después de `Page information` número 1 porque el orden lógico de segmentos se conserva. Dos segmentos de perfiles para la misma página se rechazan en ambas organizaciones, incluida la validación del pase de datos en acceso aleatorio. Falta el corpus de perfiles completo. `jbig2/bounded.rs::process_profiles`. |
| 53 | Tables / user-defined Huffman tables | Parcial | Parsing acotado y uso/validación de tablas personalizadas implementados; falta conformidad exhaustiva de valores y casos límite. `huffman_bounded.rs`, `jbig2/bounded.rs`. |
| 62 | Extension | Parcial | Comentarios T.88 de uno/dos bytes validados, incluido el terminador adicional tras el último par; los flags `Dependent` y `Necessary` no cambian el formato del comentario. Extensiones necesarias desconocidas rechazadas. Una regresión detectó que el conteo impar de terminadores aceptaba un último par incompleto. El soporte de color de Amendment 3 usa flags de región y segmento de paleta 54, no el segmento 62; las rutas genérica y de texto inmediatas están implementadas. `jbig2/bounded.rs::process_extension`. |

JBG-07/JBG-14: `fully_skipped_arithmetic_halftone_needs_no_plane_buffers`
reproduce el caso de dos celdas con `HENABLESKIP` fuera de la región y dos
patrones. La ruta acotada valida la terminación MQ y devuelve el bitmap
inicial sin reservar planos, índices ni contextos. El presupuesto de
asignación falla en 258 bytes y pasa en 259; un MQ truncado se rechaza.
Faltan más grids mixtos con celdas visibles y omitidas y oráculos
independientes para completar JBG-07.

JBG-07/HSKIP mixto: `arithmetic-halftone-skip-mixed-page.jb2` contiene un
grid aritmético 2×1 con una celda omitida a x=-1 y una visible a x=0.
Dos patrones MMR 1×1 (blanco y negro) proceden del strip libtiff ya
registrado. El bitplane MQ `ff ac` produce índice 1 para la celda visible.
`jbig2dec` 0.20 devuelve P4 1×1 con raster `0x80`. Poppler 24.02.0
extrae del PDF generado un PNG de 1 bit con scanline `00 ff` sin avisos,
pero esa scanline es blanca y contradice el píxel negro de T.88 y
`jbig2dec`; tampoco `pdftoppm` lo pinta. Es la divergencia de `HSKIP`
descrita más abajo y no cuenta como oráculo positivo.
`qpdf --check` acepta el PDF. El contrato público compara muestras
JBIG2 `0x80` y PDF `0x7f`, con límite de salida 1/0. Los SHA-256 del
stream, PDF y generador constan en `provenance.json`. Se regeneraron las
variantes previas de grid cero y patrón único, conservando sus hashes.

JBG-07/HSKIP de dos planos: el fixture
`arithmetic-halftone-skip-three-patterns-page.jb2` usa los tres patrones
rectangulares MMR ya registrados. Su grid 2×1 omite la celda x=-2 y
decodifica en x=0 dos bits de plano MQ `ff ac`; la reconstrucción XOR
selecciona el patrón diagonal de índice 2. La ruta pública y `jbig2dec`
0.20 coinciden en las filas 2×3 `80 40 80`; el filtro PDF devuelve
`7f bf 7f` y prueba Output 3/2. Poppler extrae tres filas blancas
(`00 ff` por fila) sin avisos; la discrepancia confirma que no es
oráculo de conformidad para esta variante de `HSKIP`.
`qpdf --check` acepta el PDF. El generador y hashes están en
`provenance.json`.

JBG-11: T.88 §7.4.8.5 define el bit 5 de `Page information` como permiso
para regiones que requieren buffers auxiliares
(https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items).
La ruta acotada lo rechazaba incluso en una página de 8×1 sin regiones.
`page_information_allows_auxiliary_buffer_capability_without_auxiliary_regions`
falló en RED y pasa al conservar ese permiso; la misma prueba rechaza una
región intermedia con el bit 5 desactivado. T.88 §8.2 también exige que al
cerrar la página no quede ningún buffer auxiliar sin usar. La prueba
`unused_intermediate_region_cannot_leave_an_auxiliary_buffer_at_page_end`
falló en RED: una región genérica MMR intermedia de 8×1, sin refinamiento,
producía `Ok` con una página blanca. Ahora se rechaza al procesar
`End of page` y al cerrar un stream PDF embebido sin ese segmento.
Los 117 tests JBIG2 focales pasan; la suite de biblioteca posterior pasó
6918/6921 pruebas (3 ignoradas), junto con formato, Clippy de biblioteca
con `-D warnings` y `git diff --check`. Quedan pendientes las combinaciones
completas de buffers auxiliares y refinamientos; la fila 48 sigue parcial.
En la cabecera standalone, el bit 3
no es reservado: [T.88 Amendment 3, Annex D.4.2](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-201105-S%21Amd3%21PDF-E&lang=e&type=items)
lo asigna a la extensión de color. Por ello no se cambió el rechazo de los
bits 4–7 ni se atribuyó ese bit a un error.

El contrato `generic_refinement_segments_decode_against_the_page_buffer`
contenía un stream con región intermedia y bit 5 de página desactivado.
Se corrigió el fixture a `0x26` (antes `0x06`); sus casos inmediato,
referenciado y reordenado conservan el mismo bitmap esperado. Los 40
contratos JBIG2 pasan con la validación normativa activa.

El generador propio
`oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_auxiliary_oracle.py`
envuelve una cadena válida de regiones intermedias (segmentos 48, 36, 40 y
42; página 1×1 con flags `0x66`) en un XObject PDF con `JBIG2Decode`. La
versión anterior usaba un refinamiento tipo 40 sin referencia, contrario a
T.88 §7.3.1, por lo que se reemplazó junto con su prueba de presupuesto. El
stream JBIG2 embebido actual
tiene SHA-256
`f7c0519bf8120d735e2bcca73d620581767b5436f2ee9e8a00bdef244332f092`;
el PDF determinista tiene SHA-256
`f99a54f0d00eaa6576ab32bb01ed11db2d455e7515d2d9def07f9b3df557b205`.
`qpdf --check` acepta el PDF y Poppler 24.02.0, con
`pdftoppm -r 72 -mono -singlefile`, produce `P4`, 1×1, raster `0x80`
(negro), igual que `generic_refinement_segments_decode_against_the_page_buffer`.
El stream embebido está congelado en `jbig2-auxiliary-refinement-page.jb2`;
El mismo generador con `--generic` crea una región genérica MMR intermedia
(tipo 36) y un refinamiento inmediato (tipo 42); el bit 6 de página permite
el operador REPLACE de la región. El stream `jbig2-auxiliary-generic-page.jb2`
tiene SHA-256
`1ef6a011a2dbb4c689a86e7a2aa8e7edaa54ccd1ca171bf473424c96407b77a1`;
su PDF tiene SHA-256
`f870918fbbf999133a95ee4e0e81438e1d63eecc649ed5fbb65774612c577e8d`.
Poppler también produce raster `0x80` sin error.
`auxiliary_refinement_pdf_filter_matches_poppler_oracle` obtiene `0x7f`
para ambos streams por la ruta pública PDF (`0` en el bit visible después
de invertir la polaridad JBIG2) y rechaza un límite de salida de cero.
Los 41 contratos JBIG2 pasan. Estos dos casos aportan oráculos positivos
para esas cadenas auxiliares, sin cubrir todas las variantes de composición.

JBG-08: T.88 §7.4.4.1.4 codifica `GRAYMAX` en cuatro bytes, como uno menos
que el número de patrones. La ruta acotada rechazaba cualquier cantidad mayor
que 65 535 antes de consultar el presupuesto. Una regresión de 65 536 patrones
de 1×1 exige `LimitKind::Work` cuando `max_work=65_535`; otra comprueba que
65 536 patrones blancos aritméticos se reconstruyen completos con el
presupuesto predeterminado. Los cinco bytes MQ `ab ff 7f ff ac` fueron
generados con el codificador de muestra de ITU T.88 (2018), calibrado con el
ejemplo H.2, mediante 65 536 decisiones `contexto 0, bit 0` y la terminación
de la figura E.11. SHA-256 de los bytes:
`ee631459913373dd2440a44ec349dbdcbc44fa7e59bc72689b9c884afc6bfa36`.
Una fila T.6 blanca de 65 536 píxeles (`80`, modo vertical 0) confirma el
mismo límite en MMR. El vector MQ prueba el corte del bitmap colectivo; ninguno
demuestra la cobertura de todas las plantillas ni de patrones multibanda.

JBG-01/JBG-11: T.88 §7.4.9 exige que `End of Page` sea el último segmento
asociado a esa página. Una extensión opcional válida con asociación de página
después del marcador se aceptaba y producía `Ok` con la imagen. La regresión
falló en RED y ahora `strict_segment` la rechaza antes de procesar su cuerpo.
La comprobación cubre todos los tipos asociados a una página; los segmentos
globales (asociación 0) se tratan aparte.

JBG-11/JBG-14 en páginas con altura desconocida: la página empezaba con un
bitmap de una stripe. Una región de la segunda stripe se componía antes de
`End of Stripe`, cuando el bitmap aún era demasiado bajo, y se descartaba.
La regresión `unknown_height_page_keeps_region_in_second_stripe` falló en RED
con cuatro filas vacías y ahora conserva el píxel en la tercera fila. La
ruta reserva salida por altura antes de crecer y `End of Stripe` reserva solo
las filas restantes; el límite exacto de cuatro bytes pasa y el de tres
falla con `LimitKind::Output`. No cubre todavía todos los órdenes de regiones
y marcadores de stripe.
T.88 §7.4.10 prohíbe que una región posterior a `End of Stripe` modifique
filas ya cerradas y que una región anterior alcance filas bajo el marcador:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items.
La ruta acotada aceptaba ambas secuencias; en el segundo caso recortaba
silenciosamente el píxel al finalizar la página. Dos regresiones fallaron en
RED y ahora se rechazan con causas específicas. El seguimiento se aplica a
regiones inmediatas de páginas striped y se reinicia en cada marcador.

JBG-11/JBG-14: `PageBuffer::compose_region` convertía `x/y` de `u32` a
`i32` sin comprobar el rango. Una región en `u32::MAX` de dos píxeles podía
aparecer en el borde opuesto de una página pequeña. La regresión falló antes
de la corrección; ahora las coordenadas que empiezan fuera del bitmap se
descartan antes de convertirlas. La prueba de la ruta pública con una región
genérica inmediata MMR confirma que `x` o `y = u32::MAX` dejan la página
vacía. Esto no cierra las demás variantes de composición ni sus límites.

JBG-04/JBG-11: T.88 §7.4.8.5 prohíbe asociar segmentos de región de
refinamiento a una página si el bit 1 de sus flags es cero. La ruta estricta
omitía esta comprobación. La regresión pública para los tipos 40, 42 y 43
falló antes de la corrección y ahora los rechaza antes de decodificar sus
bitmaps. El fixture positivo de refinamiento de página activa el bit 1; sus
resultados siguen siendo los mismos. Esto cubre una regla estructural, no la
matriz completa de refinamiento ni de composición.

JBG-11: T.88 §7.4.8.5 exige que, sin el bit 6 de override, las regiones
directas asociadas declaren el operador predeterminado de la página. La ruta
estricta usaba ese operador pero aceptaba un operador distinto en el segmento.
Una prueba con región MMR inmediata falló en RED para `REPLACE` frente a la
página `OR`; ahora la rechaza y acepta la misma región cuando declara `OR`.
La regla se comprueba para los tipos directos 4/6/7, 20/22/23 y 36/38/39.
Los refinamientos tienen las excepciones de §7.4.7.5 y no usan esta regla.
Una tabla de verdad en `immediate_region_combination_operators_match_pixel_truth_tables`
comprueba en la ruta pública los cinco operadores OR/AND/XOR/XNOR/REPLACE
con fondo blanco y negro, tanto con override de región como con los cuatro
operadores predeterminados de página (18 combinaciones). La región MMR cubre
una fila de una página de dos;
el segundo renglón conserva su valor inicial. Se comparan solo los dos bits
visibles de cada fila, sin atribuir significado a los bits de padding. Aún
faltan más órdenes y posiciones de composición. Un segundo vector público
concatena tres regiones MMR inmediatas: `REPLACE` coloca un píxel negro,
`XOR` lo borra por solapamiento y `OR` coloca otro en el borde derecho con
recorte horizontal. El resultado exacto es `[0x40, 0]` en una página 2×2.
Esto cubre un caso de superposición y uno de recorte, no todas las variantes.

La ruta acotada hace dispatch explícito y rechaza tipos sin implementación,
framing truncado y páginas incompletas; no sintetiza `[0]` como imagen. El
router histórico no acotado sigue siendo una superficie distinta y no cuenta
como evidencia de conformidad de la ruta estricta.

## Matriz de otros requisitos JBIG2

| Requisito | Estado | Evidencia y siguiente verificación |
|---|---|---|
| Organización secuencial/aleatoria | Parcial | Ambas organizaciones standalone implementadas y validadas con contratos. Un mismo documento de dos páginas con cuerpos genéricos MMR distintos produce páginas idénticas a `jbig2dec` 0.20 en ambas organizaciones; Output, Pages y Segments usan fronteras acumuladas exactas. Falta el corpus T.88 completo y demostrar todos los casos de framing. `jbig2/bounded.rs::random_access_segments`. |
| Referencias y dependencias | Parcial | Existencia, orden, asociación y retención se validan; los tipos de referencia permitidos dependen del codec implementado. Las regiones genéricas y de texto con `COLEXTFLAG=1` admiten referencias a paletas 54, resueltas en orden; las regiones binarias con esas referencias se rechazan. Falta cobertura de conformidad completa. `jbig2/bounded.rs::validate_segment_header`. |
| Globals PDF | Parcial | Streams globales directos e indirectos se resuelven/decodifican dentro del presupuesto común. La ruta PDF acotada rechaza segmentos globales en el stream de página y acepta el mismo segmento en `JBIG2Globals`. Un archivo autónomo de dos páginas reutiliza un diccionario de patrones global retenido y coincide con `jbig2dec` en organización secuencial y aleatoria. Un PDF de dos imágenes comparte un único objeto indirecto `JBIG2Globals`; Poppler extrae ambas y `PdfDocument::decode_stream_with_limit` resuelve la referencia global de cada imagen con límites exactos. Otra variante comprime los globals con Flate, aplica un predictor PNG con `DecodeParms` indirecto y coincide también con Poppler; una tercera hace indirecto el nombre del filtro. El parser resuelve ambos metadatos internos y limita el intermedio. Ampliar corpus de reutilización y semántica de interacciones entre streams PDF. `jbig2/bounded.rs`, `parser/document.rs::resolve_jbig2_globals`. |
| Huffman estándar y tablas personalizadas | Parcial | La ruta acotada implementa B.1–B.15 y tablas del segmento 53. `annex-b-huffman.json` cubre las 15 tablas estándar, 184 filas y 498 casos de valores exactos, límites y OOB; `huffman_bounded.rs` y `custom.rs` prueban además el ejemplo B.4, prefijos/rangos de hasta 255 bits y presupuestos. Falta corpus diferencial y normativo completo para combinaciones de selección y valores personalizados; JBG-09 sigue parcial. |
| Aritmética/MQ | Presente con cobertura pendiente | `mq_coder.rs`; los segmentos aritméticos acotados comprueban terminación MQ. El fixture Annex H embebido coincide con `jbig2dec`. TT3 original obtiene IAEX `-5`; su codificador de muestra escribe dos runs IAEX cero para tres símbolos. Tras corregir esos runs, referencia, retención y EOF en copias temporales de TT3 y TT4, los 448 bytes bounded coinciden con `jbig2dec` y sus BMP del paquete. TT7 reparado coincide con el BMP del paquete al activar además el bit de plantilla extendida, pero `jbig2dec` rechaza los 12 AT como NYI. `jbig2dec` advierte sobre terminación MQ en TT3/TT4, así que no se afirma conformidad exhaustiva. TT5, TT6 y TT8 requieren reparación/verificación individual y más casos de contexto. |
| Refinement | Parcial | Codec acotado integrado en símbolos, texto y segmentos 40/42/43, con presupuesto, templates 0/1 y TPGRON; falta evidencia normativa diferencial exhaustiva y cobertura de stripes. `refinement_bounded.rs`, `symbol_dict/bounded.rs`, `jbig2/bounded/regions.rs`. |
| Límites de recursos | Parcial | Presupuesto acumulado cubre input/output/allocation/work/segmentos/referencias/páginas y filtros de globals. `jbig2/header.rs::parse_bounded` cobra bytes reales de `Vec<bool>`/`Vec<u32>` y trabajo de flags/referencias; la forma corta tiene fronteras Allocation 261/262 y Work 2/3, y la larga 281/282 y 10/11. El cierre de página cobra Work por revisar la metadata de segmentos en busca de buffers auxiliares sin consumir (frontera aislada 2/3). Aplicar retención cobra además las referencias y el flag propio (3/4 para tres referencias). Validar dos referencias de diccionario consume seis unidades por las tres pasadas; una extensión consume dos por la asociación de página. La comprobación previa de existencia/orden también cobra su pasada en streams embebidos, secuenciales y de acceso aleatorio. Los fixtures acumulativos fallan/pasan en 34/35 para refinamiento auxiliar y 471/472 para texto refinado. Falta auditar las demás reservas y agotar los casos exactos/uno-sobre del contrato. `jbig2/budget.rs`, `decode_budget.rs`. |
| Color de T.88 | Parcial | El segmento 54 decodifica y retiene paletas RGB/sRGB/Adobe RGB de precisión 8/16/32 bits bajo presupuesto; admite la cadena extensible de flags sin un máximo arbitrario y carga cada byte al presupuesto de trabajo (prueba de diez bytes y límites exacto/uno menos). Regiones genéricas inmediatas con `COLEXTFLAG=1` usan IDs de color predeterminado o paleta referida, REPLACE y cobertura transparente; hay pruebas para el píxel rojo, paleta referida y borrado por transparencia. La sección de color de texto se divide por su longitud final y decodifica runs T.45 a IDs, con comprobación exacta de NCOMP/COMPLEN/NVALS, fronteras y presupuesto. El texto inmediato aplica el ID de cada instancia al símbolo y compone con cobertura transparente; pruebas públicas conservan muestras de paleta 54 referida de 8/16/32 bits y rechazan OR externo, además de los casos de paleta predeterminada y reemplazo de varios símbolos. TT8 del corpus oficial usa `NCOMP=3` en su sección T.45, contrario a la restricción `NCOMP=1` de T.88 §6.4.12.2, y no valida esta ruta. Faltan las demás variantes de regiones intermedias coloreadas, vectores normativos de texto coloreado y oráculos diferenciales de color. Fuente normativa: T.88 Amendment 3, cláusulas 6.2.7, 6.4.12, 6.8 y 7.4.16; T.45 §2.1. |

JBG-10, terminación finita: `mq-finite-edges.json` incluye 266 casos
producidos con un codificador MQ externo basado en el ejemplo ITU 2018 H.2
y la terminación de la figura E.11. Entre ellos, `short-1-1-minimized`
codifica una decisión en un solo byte `ff`; también hay secuencias más largas
minimizadas a ese byte. `finite_mq_edges_match_external_itu_encoder` verifica
los bits decodificados y `ensure_terminated` para todos los casos. Por ello,
la longitud de un byte no es por sí misma evidencia de truncamiento; los
casos de terminación inválida deben distinguirse por el contenido y el
estado de lectura. Esto delimita la validación pendiente de JBG-10, sin
convertir el corpus finito en prueba de todas las secuencias MQ.

JBG-03/CCF-03, MMR de longitud conocida: T.88 §6.2.6 nota 2 permite
omitir EOFB o, si está presente, saltar los bytes que queden dentro del
bloque de tamaño conocido. La prueba
`known_length_jbig2_mmr_skips_bytes_after_optional_eofb_only` decodifica
una fila blanca con y sin EOFB, acepta un byte adicional después de EOFB
y rechaza el mismo byte si EOFB falta. Es un caso normativo de frontera;
no prueba todas las variantes de terminación MMR.

JBG-02/JBG-04, consumidores de regiones intermedias: T.88 §7.3.1
permite que solo un segmento que no sea extensión refiera cada región
intermedia. Un contrato público encadena una región genérica intermedia
tipo 36 con dos refinamientos tipo 40 que la refieren y conservan; el
segundo se rechaza antes de `End of page`. Esto verifica la restricción
estructural en un flujo completo. La misma cadena acepta dos extensiones
que refieren la región antes de su único refinamiento, como permite la
excepción de la cláusula. Quedan otras combinaciones de retención y
organizaciones por verificar.

JBG-03/JBG-14, coordenadas del contexto aritmético: la ruta de
plantillas convertía `x/y` de `u32` a `i32` antes de sumar desplazamientos.
Con `x = u32::MAX`, un píxel en `(0,0)` aparecía indebidamente en el
contexto de `(u32::MAX,1)`; la regresión dio valor 64 en vez de cero.
El muestreo usa ahora coordenadas `i64` y verifica los límites del bitmap
antes de leer. La prueba cubre plantilla normal y extendida; pasa tras
el cambio. No se afirma un oráculo diferencial de una página de ancho
extremo, que requeriría presupuestos y memoria mayores.

JBG-07/JBG-14, posiciones de grid fuera de página: la ruta halftone
calculaba la posición del patrón en `i64` pero la convertía a `i32`
antes de componer. Una celda fuera de la región cuyo X supera
`i32::MAX` fallaba por conversión, aunque T.88 §6.6.5 exige que la
colocación se recorte al bitmap de destino. `Bitmap::combine_i64`
mantiene el cálculo ampliado y recorta antes de convertir índices.
La prueba focal usa un grid de 8 355 969 celdas de un solo patrón, con
origen y vector válidos, sobre una región de 1×1; las celdas quedan
fuera y la página permanece blanca. Otra prueba cubre posiciones
extremas positivas y negativas directamente. Faltan oráculos
diferenciales de este límite y otras geometrías halftone.

CCF-03/05, salida pública de T.6 sin compresión que cruza filas: el
vector de tabla 4 `03 c8 01 c0` de 4×2 produce `[20,10]` con
`BlackIs1=true` y `[d0,e0]` con `BlackIs1=false`, conservando a cero
los bits de padding. `decode_stream_with_limit` pasa con límite de dos
bytes y rechaza uno. Se intentó obtener un oráculo externo para el
mismo strip: libtiff 4.5.1 con `GROUP4OPT_UNCOMPRESSED` informó
`Uncompressed data (not supported)` y Poppler 24.02.0, dentro de un
PDF aceptado por `qpdf --check`, informó `Bad two dim code (0001)`.
Ninguna salida de esos decodificadores cuenta como confirmación de los
píxeles; el vector sigue sustentado por la tabla normativa T.6.

JBG-12, perfiles que prohíben refinamiento: las tablas F.5, F.7 y F.8
de T.88 indican que los perfiles 5, 7 y 8 no admiten regiones de
refinamiento. La ruta estricta aceptaba una página 1×1 con segmento
tipo 42 y perfil global 5; un contrato público falló en RED. Ahora
rechaza tipos 40/42/43 cuando el perfil global o de página activo los
prohíbe. Si el perfil de página aparece después del refinamiento, su
procesamiento revisa la metadata ya recibida; el contrato cubre esta
secuencia embebida y de acceso aleatorio. La misma región pasa bajo
perfiles 1–4, que admiten refinamiento de plantilla 1. El cambio no
valida todavía las restricciones de codificación, plantillas, stripes
y agregación de símbolos de los demás perfiles del anexo F.

JBG-14/paleta 54: la reserva de Work para muestras RGB usaba la cantidad de
componentes, igual a tres por color, pero el bucle lee 6 o 12 bytes por
color si `CPCOMPLEN` es 2 o 4. La prueba
`wide_palette_components_charge_every_payload_byte` falló en RED con límite
6 para un valor U16; tras reservar `payload_bytes` antes de crear el vector,
6 falla/7 pasa para U16 y 12 falla/13 pasa para U32 (un byte de flags más el
payload). Una segunda prueba RED/GREEN detectó que los seis bytes de cabecera
no cobraban Work. La carga actual es de un byte por cada byte leído: U16
falla/pasa en 12/13, U32 en 18/19 y la paleta U8 de diez bytes en 9/10.
Pasan 5 pruebas focales de paleta y 57 contratos públicos JBIG2; antes de
este último ajuste pasaron 6967/6970 pruebas de biblioteca (3 ignoradas).
La fila JBG-14 continúa parcial por otros recorridos. Pasan formato, Clippy con
`-D warnings` y `git diff --check`.

JBG-14/color de texto T.45: `text_colour_ids` cobraba una unidad por run más
unidades por ID expandido, pero un run extendido de longitud cero consumía
cuatro bytes de sección con una sola unidad de Work. Una prueba RED/GREEN
fija el caso de 16 bytes de sección y un ID: 16 falla, 17 pasa. La reserva
actual cobra los bytes de sección y los IDs expandidos antes de crear el
vector; pasan las tres pruebas focales, los 57 contratos públicos JBIG2 y
6969/6972 pruebas de biblioteca (3 ignoradas). Pasan formato, Clippy con
`-D warnings` y `git diff --check`.
La fila continúa parcial por las demás reservas y variantes de color.

JBG-14/render coloreado: incluso sin regiones, `render` inicializa un
vector de índices y otro de cobertura con un elemento por píxel, pero no
cargaba ese trabajo. Una prueba RED/GREEN de página 2×1 fija Work 3 falla/4
pasa; la reserva ocurre antes de crear los vectores. Pasan 60 pruebas focales
del decoder acotado y 57 contratos públicos JBIG2. Aún faltan las demás
rutas y combinaciones de presupuesto para cerrar JBG-14.

JBG-14/API-08/color: el contrato público
`colour_page_output_limit_covers_indices_and_coverage` verifica una página
coloreada vacía 2×1: dos índices de cuatro bytes y dos coberturas de un byte
requieren diez bytes de Output; el límite 9 falla con `LimitKind::Output` y
10 produce la estructura coloreada completa. Pasan 58 contratos públicos
JBIG2. Falta cubrir más geometrías y otros límites acumulativos.

JBG-13: la prueba pública de refinamiento auxiliar espera `0x7f` para una
imagen PDF de un píxel negro: solo el bit más alto es visible. Un cambio que
ponía a cero el relleno devolvía `0x00` y rompía ese contrato sin demostrar
una exigencia normativa sobre los siete bits sobrantes. Se retiró el cambio;
la comparación de píxeles visibles y el oráculo Poppler permanecen vigentes.

JBG-14: cada instancia de texto coloreado cobraba trabajo por buscar la
paleta, pero no por recorrer sus píxeles visibles. Una regresión de un símbolo
10×10 falló en RED: aceptaba `max_work=100` aunque el coste es 1 de búsqueda
y 100 de píxeles. Ahora reserva ambos antes de modificar la salida: 100 falla
y 101 pasa. Una instancia recortada a 5×5 falla con 25 y pasa con 26; al
fallar, la paleta y la cobertura siguen vacías. Esta prueba focal no agota
los demás recorridos de JBG-14.
La composición directa sobre `PageBuffer` tenía la misma omisión: una región
10×10 aceptaba Work 99. `store_region` reserva ahora 100 píxeles antes de
dibujar (99 falla, 100 pasa); recortada a 5×5, 24 falla y 25 pasa. Los
umbrales acumulados de los fixtures de refinamiento y regiones repetidas se
ajustaron por los 36/16 píxeles adicionales de cada composición. Los 44 tests
focales de `jbig2::bounded::tests` pasan; falta auditar los demás caminos.
En páginas striped, `grow_checked` y `trim_checked` también copiaban el
bitmap anterior sin cargar ese recorrido: crecer 2×1 a 2×2 necesita cuatro
unidades por inicializar el bitmap nuevo y dos por copiar el anterior (Work
5 falla, 6 pasa); recortar 2×2 a 2×1 necesita dos más dos (3 falla, 4 pasa).
El presupuesto se reserva antes de mutar la página y conserva el píxel
existente. Esto amplía JBG-14; no agota las demás rutas de crecimiento.
`process_refinement_region` tenía dos copias adicionales sin Work: desde la
página y desde una región intermedia. El fixture público de refinamiento
auxiliar 1×1 atraviesa ambas; antes aceptaba 18 unidades, y la regresión RED
exige ahora dos unidades más (19 falla, 20 pasa). Ambas ramas reservan el
recorrido antes de crear y llenar el bitmap de referencia. Esto no demuestra
la contabilidad de todos los codecs de refinamiento.

JBG-01: T.88 §7.1/D.1–D.3 exige números de segmento crecientes en las dos
organizaciones standalone, pero permite otro orden físico en streams embebidos:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items.
Los casos secuencial y random-access con números únicos descendentes se
aceptaban; la regresión falló en RED y ahora se rechazan. Un stream embebido
con orden físico no creciente sigue decodificando. En random-access, la
validación de `End of Page` pasó del pase de encabezados al de datos: una
extensión de página posterior al cierre falló en RED y ahora se rechaza.
Los fixtures standalone que antes daban por válido `End of Page` con número
`0xFFFFFFFE` seguido de `End of File` número 3 se renumeraron; los perfiles
positivos también usan ahora números crecientes. No se alteró el corpus
embebido, para el que T.88 permite otro orden físico.

El pase embebido decodificaba en orden físico y rechazaba una referencia
lógica válida cuando el segmento referido aparecía después en los bytes.
La regresión coloca una región de refinamiento inmediata número 2 antes de
su región intermedia referida número 1; falló en RED y ahora produce el píxel
esperado. La ruta embebida lee los cuerpos en orden físico y los procesa por
número de segmento, con cargo de memoria por encabezado y de trabajo por la
ordenación. Los 38 contratos JBIG2 pasan. Faltan vectores normativos y más
órdenes de segmentos para cerrar JBG-01.

JBG-13: PDF 32000-1 §7.4.7 exige quitar los segmentos `End of Page` y
`End of File` de los streams PDF y colocar los segmentos con asociación de
página 0 en `JBIG2Globals`:
https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/PDF32000_2008.pdf.
La ruta PDF acotada requería `End of Page`, por lo que rechazaba una página
válida que terminaba al acabar el stream. La prueba falló en RED; ahora la
página se finaliza al terminar el stream. Se rechazan ambos marcadores dentro
del stream de página y los segmentos globales fuera de `JBIG2Globals`.
Una página de altura desconocida exige su último `End of Stripe` para fijar
la altura final. La API genérica `decode_embedded` conserva su contrato de
cierre explícito; estos cambios corresponden a la ruta PDF acotada.
El fixture Annex H se pasa por `decode_stream_with_limit` sin su segmento
`End of Page`, con su stream global separado: la salida PDF coincide byte a
byte con `annex-h-samples.bin`; un límite de output un byte inferior falla.

JBG-04/JBG-11: T.88 §7.4.7.5 exige `REPLACE` en un refinamiento sin referencia
intermedia; el bit de override de la página no sustituye esa regla. Una
región aritmética blanca sobre una página inicialmente negra falló en RED:
se componía con `OR` y dejaba el píxel negro. Ahora usa el operador propio
del refinamiento y deja el píxel blanco. En una página striped de altura
desconocida, la referencia de página para una región en la segunda stripe
tomaba cero en filas aún no materializadas, aunque el píxel predeterminado
era uno. El caso TPGRON falló en RED con `[0x80, 0]`; tras inicializar la
referencia con el fondo de página, produce `[0x80, 0x80]`. Ambos casos pasan
por `decode_embedded`; no sustituyen un corpus diferencial amplio.

Los fixtures `arithmetic-height-classes-0/1` amplían JBG-06 con dos clases
sucesivas: símbolo negro de 1×1 y símbolo de 1×2 con píxel negro en la segunda
fila. El encoder MQ de muestra de ITU 2018, calibrado contra H.2, produce
`93fb082fffac`; Poppler 24.02.0 y la ruta pública acotada coinciden para
ambos IDs de texto. La fila sigue parcial por las demás variantes de alturas,
anchos, refinamiento/agrupación y los oráculos contradictorios.

## Matriz CCITT

| Requisito | Estado | Evidencia |
|---|---|---|
| Group 3 1D (CCF-01) | Demostrado | El decoder estricto usa tablas T.4. Los 206 strips libtiff inventarían las palabras realmente emitidas: terminales blancos 0–63, negros 1–63 y maquillaje de ambos colores 64–2560; una regresión normativa cubre negro cero entre dos carreras blancas. Seis strips libtiff de 8193 píxeles cubren carreras compuestas, superiores a 2560 y maquillaje concatenado; 60 strips Group 3 1D de 12 filas ejercitan patrones alternos, anchuras y alineación. Pruebas de RTC/EOB/EOL, filas y bits finales completan la matriz. Se cotejan píxeles exactos y el generador nuevo comprueba TIFFReadEncodedStrip contra la fuente. Regresión: 51/51 pruebas CCITT acotadas y 14/14 de filtro público; formato y diff correctos. Detalle y hashes en la sección CCF-01 del plan. |
| Group 3 2D | Parcial | Implementa modos vertical/pass/horizontal sin fallback a 1D. Pruebas incluyen secuencia mixta T.4: referencia 1D y segunda fila 2D con dos V(-1) más V(0); se rechaza 2D en la primera fila. PDF 1.7 §3.3.5 distingue `K` negativo/cero/positivo, pero no valores positivos entre sí: se retiró la comprobación de cadencia numérica que rechazaba un strip válido con `K=1`; el mismo vector libtiff 4.5.1 de ocho filas y 32 píxeles coincide byte a byte con `K=1`, `2` y `4`. RTC de mixed-mode valida seis palabras EOL+tag (T.4 §4.2.4). Se rechaza un límite de salida de 31 bytes. Faltan corpus T.4 completo y diferencial más amplio. `ccitt_bounded.rs::row_2d`, `group3_end_of_block_uses_six_eol_tag_words_for_mixed_mode`, pruebas `group3_2d_*`. |
| Group 4 | Parcial | Corpus congelado de 11 vectores cubre pass, horizontal, V(0), VR/VL(1..3), referencias sucesivas, EOFB y patrones; fixture `tests/fixtures/issue882/ccitt-t6-group4.json`, SHA-256 `f18d8077ddd9454e4131eee593846f9febdd32a847d7f3c58ed6507f8961f3a1`. Una prueba diferencial adicional codifica y decodifica con `fax` 12 filas para cada uno de 138 anchos (1–129 y límites hasta 1728), con filas uniformes, alternas, partidas y seudoaleatorias; la ruta acotada coincide para `BlackIs1` verdadero/falso, incluidos anchos no múltiplos de ocho. La prueba temporal con `libtiff/test/images/testfax4.tiff` (SHA-256 `42df253cef26450582d4810ff237cb1a1725cce9a27afb50ea89aa42b3e172b9`, 2453×3369, una strip Group 4) coincide byte a byte con su referencia LZW `test/refs/o-testfax4.tiff` (SHA-256 `e0c4d51726bb2b521820a491a809b022ee415a617b26f4eebd7b4e1dd4012461`) y con el decoder independiente `fax`. La causa era reconstruir transiciones de referencia desde píxeles, lo que perdía transiciones repetidas en x=0; el decoder conserva ahora las transiciones derivadas de códigos 1D/2D. Dos regresiones sintéticas comprueban el Pass inicial seguido por modos horizontal y vertical con aristas duplicadas en x=0. Muestra y referencia siguen solo en `/tmp`: el adjunto 503 del reporte de error de 2013 de Jason Summers no declara licencia; el dominio público de `libtiff-pics` no lo cubre. No se añadió material externo al repo. Falta oráculo independiente para la extensión sin compresión que cruza filas y ampliar corpus de variantes. `ccitt_bounded.rs::row_2d`. |
| Parámetros y límites | Parcial | La ruta de filtros acotada rechaza tipos/rangos inválidos y comparte contabilidad de output, allocation y work. CCITT reserva el scratch antes de decodificar y carga allocation al crecer la salida, Work por bits de input y por cada fila real: con dos filas T.6 y EOFB, `max_bytes=4`, allocation 89 falla/90 pasa y Work 47 falla/48 pasa. `Rows=100` ya no preasigna cien filas si EOD llega tras una: allocation 88 falla/89 pasa para una fila T.4; tres filas T.6 fallan/pasan en 90/91, pues el crecimiento geométrico se ajusta al presupuesto disponible. Los ceros finales de EOD no cobran una fila fantasma. `DamagedRowsBeforeError` acepta recuperación solo con `EndOfLine=true` y `K≥0`: busca el siguiente EOL con cargo de Work, copia la fila anterior si era válida o usa blanco, conserva las transiciones para la siguiente fila 2D y limita el número total de filas recuperadas. Las regresiones sintéticas cubren primera fila, daños consecutivos, límite 1/2, ausencia de EOL de recuperación, allocation 98/99, agotamiento de Work, `EncodedByteAlign=true` y RTC tras una fila dañada; falta un corpus diferencial de errores y más combinaciones de alineación/RTC. El API de compatibilidad antiguo conserva parsing permisivo fuera de la ruta acotada. |
| Composición de filtros (CCF-06) | Parcial | La ruta pública acotada verifica `ASCIIHexDecode` seguido de `CCITTFaxDecode` con `DecodeParms` en el índice 1. Un strip T.6 de cinco píxeles generado por el codificador independiente `fax` produce `0xa8` con `BlackIs1=true` y `0x50` con `BlackIs1=false`; los bits de relleno permanecen a cero. Hay seis órdenes de tres filtros: `ASCIIHexDecode`/`RunLengthDecode`, `ASCIIHexDecode`/`FlateDecode` y `ASCII85Decode`/`LZWDecode` en ambos órdenes, seguidos de `CCITTFaxDecode`. Todos usan parámetros CCITT en el índice 2 y producen `0xff`; los límites de intermedio exacto/uno menos se verifican. Una cadena `LZWDecode` con predictor PNG antes de CCITT verifica además parámetros distintos en los índices 0 y 1, y límite de intermedio 1/2. La API de documento resuelve valores escalares indirectos de parámetros CCITT, además del diccionario: una fila T.4 con `Columns` y `EndOfBlock` indirectos decodifica `ff` y respeta Output 0/1; ciclos y tipos inválidos se rechazan. Faltan más órdenes y combinaciones del contrato. `parser/filters.rs`, `parser/document.rs`. |

CCF-06 tiene además oráculos de renderizado independientes para ambos órdenes.

CCF-05: `budgeted_group4_accepts_input_above_legacy_cap_when_limits_permit`
falló antes de la corrección porque el decodificador rechazaba toda entrada
mayor de 64 MiB, incluso con un presupuesto explícito superior. La ruta
acotada acepta ahora 64 MiB + 1 byte de entrada para una fila T.6 con
`Rows=1`, y la API de compatibilidad mantiene su tope. La ruta acotada usa
también el límite de salida configurado sin recortarlo a 256 MiB. Los
presupuestos predeterminados mantienen 64 MiB de entrada y 256 MiB de salida.
Quedan pendientes otras fronteras CCF-05.
`generate_ccitt_optional_eol_oracle.py` crea `asciihex-runlength-ccitt.pdf`
(SHA-256 `2f20e6cbbbf55e9dc00e45383d3ce0e5dea04a0fc945ae9cf47ad16771bb67b4`)
y `runlength-asciihex-ccitt.pdf` (SHA-256
`00517ae481624741bc78de10cc6ebb1294380a3cddc2e326d13b95ba81d36d43`).
Ambos pasan `qpdf --check`; `pdfimages -png` de Poppler 24.02.0 extrae
imágenes de 8×1 con scanline PNG `00 ff` (filtro 0, ocho píxeles blancos),
igual que la salida `0xff` del contrato público acotado. Los hashes de los
PDF previos del mismo generador permanecen iguales. Los oráculos cubren los
dos órdenes concretos y el índice 2, no los demás órdenes CCF-06.

CCF-06/Flate: el mismo generador crea otros dos PDF propios (código fuente
del repositorio, sin material de terceros): `flate-asciihex-ccitt.pdf`
(SHA-256 `638646e7e97f77c31d1f67308b08b60d60f5d370b94bed3167e8b1d4d7b41af8`)
y `asciihex-flate-ccitt.pdf`
(SHA-256 `71c1f7782c8ffb15dfd28874808676ba1f9c10025ce97dfd4be19d40b80619b4`).
Ambos contienen imagen DeviceGray 1 bpp de 8×1, `K=0`, `Rows=1`,
`EndOfBlock=false`, `DecodeParms` de CCITT en índice 2. `qpdf --check` pasa
en ambos; Poppler 24.02.0 extrae PNG idénticos (SHA-256
`9d7322715dd87d32f164fafb546f534621774d1b07b559723b975289b004c27f`),
con scanline `00 ff` después de descomprimir PNG. El contrato acotado produce
`0xff` en los dos órdenes y rechaza límites un byte inferiores al mayor
intermedio. Los PDF previos del generador conservan sus SHA-256. Falta
ampliar el conjunto de filtros y órdenes para cerrar CCF-06. Pasan los 12
tests focales, formato, Clippy con `-D warnings` y `git diff --check`.

CCF-06/ASCII85+LZW: el generador crea dos PDF adicionales con códigos LZW
de 9 bits `Clear, literal, EOD` y ASCII85 con terminador `~>`. El orden
ASCII85→LZW→CCITT tiene SHA-256
`327630e3df31a612205090f5c2cc39a8ef0df9ad048df5b75cf570c734c42269`;
LZW→ASCII85→CCITT tiene SHA-256
`eb20bd148640fa13fd7cbfddcfd174fa3dc75746f9e6ef5f774f1e83cc11e13a`.
Ambos pasan `qpdf --check`; Poppler 24.02.0 extrae el mismo PNG 8×1
(SHA-256 `9d7322715dd87d32f164fafb546f534621774d1b07b559723b975289b004c27f`),
scanline `00 ff`. La nueva prueba de filtros obtiene `0xff` con límite 4
y falla con 3, porque el intermedio de cuatro bytes debe caber completo.
Los cuatro PDF de cadenas previos conservan sus hashes. CCF-06 sigue
parcial por otras combinaciones y predictores.

CCF-06/predictor antes de CCITT: el generador crea
`lzw-predictor-ccitt.pdf` (SHA-256
`3973a1d727beb2282c7d63ffcdf151127d10131fa220b44c39ea8f51ac3a036c`).
La primera entrada de `DecodeParms` aplica predictor PNG 15 al output LZW
`00 98` y produce `98`; la segunda configura `CCITTFaxDecode` con `K=0`,
`Columns=8`, `Rows=1` y `EndOfBlock=false`. `qpdf --check` pasa y Poppler
24.02.0 extrae PNG 8×1 de scanline `00 ff` (SHA-256
`9d7322715dd87d32f164fafb546f534621774d1b07b559723b975289b004c27f`).
La ruta pública entrega `0xff` con límite 2 y rechaza 1 porque el
intermedio previo al predictor tiene dos bytes. Los PDF anteriores del
generador conservan sus hashes. CCF-06 sigue parcial por otros órdenes y
predictores.

CCF-01/02/04: `tests/fixtures/issue882/ccitt-group3-libtiff.txt` contiene 150
strips de libtiff 4.5.1: 60 Group 3 1D, 60 Group 3 mixtos 2D (ambos con
y sin `GROUP3OPT_FILLBITS`) y 30 Group 4. Cada uno tiene 12 filas y uno
de 30 anchos: 1, 2, 3, 5, 7, 8, 9, 16, 17, 20, 24, 31, 32, 33, 48, 63,
64, 65, 127, 128, 129, 255, 256, 257, 511, 1024, 1728, 1729, 2048 o
4096 píxeles. Los anchos nuevos ejercitan
códigos de run largos y el borde de byte de 1728/1729. Los patrones incluyen filas blancas,
negras, alternas, intervalos centrales, extremos negros y carreras variables.
La prueba `group3_and_group4_match_libtiff_across_widths_and_row_patterns`
compara los bytes completos con los píxeles fuente para `EndOfLine` verdadero
y falso, `Rows=12` y `Rows=0` hasta EOD, y con `EncodedByteAlign`
correspondiente; en mixto repite `K=1`,
`2` y `4`, conforme a la distinción de PDF
1.7 §3.3.5. SHA-256 del fixture:
`72a4550826aef9b57370a543d28407da73475f4fb6c513a984e779a6fba5e756`.
El generador C y los patrones fuente son originales del proyecto (MIT);
libtiff 4.5.1 solo codifica los strips. Esto amplía el diferencial
de filas y anchos; no cubre todos los modos ni cierra CCF-01/02/04.
El primer caso alineado de un píxel falló en RED al saltar al siguiente byte
después de una fila y consumir así el comienzo del siguiente EOL. Ahora se
conservan los ceros anteriores al EOL y se alinea directamente solo cuando
no sigue un EOL; los 37 tests focales de `ccitt_bounded` pasan. La regresión
anterior que alinea el comienzo del EOL también permanece verde. El strip
RED de un píxel pasa además por `decode_stream_with_limit` con `Rows=12` y
`Rows=0` y límite exacto; el límite de un byte menos se rechaza.

CCF-02/04/06: PDF Reference 1.7 §3.3.5 establece que `CCITTFaxDecode`
acepta EOL aunque `EndOfLine=false` y solo lo exige cuando es verdadero:
https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf.
La ruta Group 3 mixta exigía EOL siempre que `K>0`. Un strip sintético de
dos filas blancas (1D + 2D V(0)) sin EOL falló antes del cambio; ahora pasa
con `K=1`, `2` y `4`, y la ruta pública de filtros produce `ff ff`. El mismo
strip con `EndOfLine=true` se rechaza; con EOL explícitos se acepta.
Group 4 acepta asimismo EOL opcional antes de cada fila cuando
`EndOfLine=false` y exige el marcador al cambiarlo a verdadero; el oráculo
externo para dos filas se documenta abajo.

CCF-04: la misma tabla 3.9 exige que, con `EncodedByteAlign=true`, los bits
cero adicionales sitúen el inicio de cada fila codificada en un límite de
byte. La ruta acotada aceptaba un EOL cuyo código de fila siguiente empezaba
en el bit 39; una prueba RED/GREEN ahora lo rechaza y acepta el control cuyo
código empieza en el bit 40. Ambos casos se prueban con EOL obligatorio y
opcional, también mediante `decode_stream_with_limit`. El fixture sintético
de recuperación con EOL se corrigió para alinear el primer código; los 64
strips libtiff de Group 3 siguen pasando. El generador reproducible crea
`explicit-eol-aligned.pdf` (SHA-256
`ba027e1665508f1fe218677115e6a4fa06487e92f0934c4fafe15d8bf5c56847`)
y `explicit-eol-unaligned.pdf` (SHA-256
`0f4dc9e3a3b23cd2e12540daf67345b46d86a77443459557ccb1bdddcbbb7d81`).
Ambos pasan `qpdf --check`. Poppler 24.02.0 extrae `ff ff` de los dos:
confirma el bitmap positivo, pero no sirve como oráculo del rechazo estricto
del caso desalineado. CCF-04 sigue parcial por otras combinaciones.

Oráculo diferencial posterior para Group 3 mixto sin EOL: el generador propio
`tests/fixtures/issue882/generate_ccitt_optional_eol_oracle.py` crea un PDF
8×2 con strip `cc4d45` (primera fila blanca 1D, segunda negra 2D) y
`EndOfLine=false`. SHA-256 del PDF: `a617197d4ca4fa2da1e67e35d3f69d505c74655f17069bf9616cdaad90dc4876`.
`qpdf --check` pasa; Poppler `pdfimages -png` 24.02.0 extrae PNG 1-bit con
scanlines descomprimidas `00 ff 00 00` (byte de filtro PNG seguido de `ff`
y `00`), exactamente los bytes `ff 00` de la ruta pública acotada. El control
con EOL explícitos produce lo mismo. Con `EndOfLine=true` y sin marcadores,
Poppler deja la segunda fila blanca (`00 ff 00 ff`); nuestra ruta rechaza el
stream. `pdftoppm` remuestrea la imagen en esta página diminuta, por lo que
se usó extracción de imagen para comparar píxeles exactos. Este oráculo
cubre el strip sin EOL y sus dos filas, no las demás variantes CCF-02.
El mismo generador produce `optional-aligned-without-eol.pdf` con
`EncodedByteAlign=true`, strip `cc135140` y SHA-256
`940e1456874d8e6cfb087f2731836b6532205200f377da0443cbb5c3df227efc`.
`qpdf --check` pasa y Poppler extrae de nuevo `ff 00`. La ruta pública
coincide; un bit no nulo en los dos bits de relleno tras la primera fila se
rechaza. Esto añade una combinación de alineación al oráculo, sin cerrar la
matriz CCF-04.

Para Group 4, el generador produce `g4-optional-without-eol.pdf` con strip
`935140` y SHA-256
`2be7f8295e621fcd7e7cc0571c6bb2d7fe8463fd266f8397f1a885455e28e3c7`;
el control con EOL usa strip `001800935140` y SHA-256
`4479d6bc50b5ab7666d1e5db5dceef4feb3b822cc947ba6f27c61d65508fd676`.
Ambos pasan `qpdf --check`; Poppler `pdfimages -png` 24.02.0 extrae las
scanlines `00 ff 00 00` (filas `ff 00`) para ambos. La ruta pública acotada
coincide. Con `EndOfLine=true`, el strip sin marcadores se rechaza y el de
EOL explícitos sigue produciendo `ff 00`. Esto cierra el oráculo de EOL
opcional para esas dos filas T.6, no la matriz completa CCF-03.

CCF-01 incorpora `group3_1d_matches_libtiff_long_runs`: libtiff 4.5.1
generó un strip Group 3 1D de 1728×3 con filas blanca, negra y
blanca 800 / negra 800 / blanca 128. El generador propio
`oxidize-pdf-core/tests/fixtures/issue882/generate_ccitt_g3_long_runs.c`
verifica primero los 648 bytes de las tres filas con `TIFFReadScanline` y
emite el strip `0014d9a8009a819437001668d81301aa46a0`, SHA-256
`1fa2749adc3ded108d2661d4db2285aa7d42206738c77440c2217c9e1872bb5e`.
El decoder acotado reproduce los 648 bytes y rechaza un límite de 647.
Este vector amplía las carreras largas; CCF-01 sigue parcial por las demás
combinaciones de tabla, alineación y terminación.
El generador propio `generate_ccitt_g3_run_table.c` añadió 167 filas de 2560
píxeles: carreras blancas 0–63, cada múltiplo de 64 hasta 2496, y
2497–2560. Sus complementos negros recorren también 0–63 y los múltiplos
de 64. Verifica cada fila con `TIFFReadScanline` antes de guardar el strip
de 911 bytes en
`ccitt-g3-run-table.bin` (SHA-256
`8eecac95882efba5e6c41f96ab6395db6c5e692890e0e9014efeac9b793bbc94`).
`group3_1d_matches_libtiff_run_table_corpus` compara los 53 440 bytes de
salida en ambas polaridades. Esto recorre todos los tamaños de terminación
0–63 y los tamaños makeup múltiplos de 64 hasta 2560; no identifica aún
cada palabra de código elegida por el encoder independiente.
Tras incorporar ambos vectores y la prueba pública de recuperación, pasaron
79 pruebas CCITT; la suite de biblioteca con `--features compression` pasó
6916 de 6919 pruebas (3 ignoradas). También pasaron `cargo fmt --all -- --check`,
Clippy de biblioteca con `-D warnings` y `git diff --check`. Estos resultados
son un gate de regresión, no una prueba de cobertura normativa completa.

La recuperación de `DamagedRowsBeforeError` tiene un control reproducible en
`oxidize-pdf-core/tests/fixtures/issue882/generate_ccitt_recovery_oracle.py`.
Genera tres PDF de 8×3 píxeles: el strip válido `0013514006600330`
(negro, blanco, blanco) y el strip `0013514007fc0066` con una fila dañada,
para límites 0 y 1. `qpdf --check` acepta la estructura de los tres.
Poppler 24.02.0, con `pdftoppm -r 72 -mono -singlefile`, da bytes PBM
`ff 00 00` para el control y `ff ff ff` para **ambos** límites dañados;
en estos últimos informa `CCITTFax row is wrong length (9)`. Por tanto,
Poppler valida el control, pero no confirma la sustitución de filas dañadas
prevista por PDF 1.7, tabla 3.9. La prueba pública
`bounded_ccitt_public_filter_recovers_damaged_row_with_exact_limit` obtiene
`ff 00 00` para el control y `ff ff 00` para el caso recuperable, rechaza
el límite de dos bytes y el mismo strip con recuperación desactivada.
La diferencia queda abierta; no se
cuenta como concordancia diferencial ni como cobertura completa de CCF-04.
El probe propio `probe_ccitt_recovery_libtiff.c` envuelve los mismos strips
en TIFF Group 3 1D 8×3 y lee cada fila con libtiff 4.5.1. El control da
`ff 00 00`; el strip dañado advierte longitud 9 en la segunda fila y da
también `ff 00 00`. Libtiff confirma de forma independiente que la tercera
fila codificada es blanca, mientras su segunda fila no aplica la
sustitución exigida por `DamagedRowsBeforeError` en PDF. Por tanto sigue
sin ser oráculo del resultado completo `ff ff 00`. El código MIT, hashes
de ambos strips y resultado están en `provenance.json`.

T.6 §2.4.1.1 fija EOFB en exactamente 24 bits y §2.4.1.2 permite después
solo bits cero de relleno:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items.
La ruta acotada antes admitía un cero adicional antes del primer EOL y un
bit uno en el relleno final; la regresión `group4_eofb_requires_exact_t6_codewords`
demostró ambos fallos en RED. Ahora exige las dos palabras exactas y comprueba
el relleno hasta el siguiente límite de byte, sin consumir bytes de un plano
MMR posterior. La fila Group 4 sigue parcial por cobertura diferencial.

La referencia PDF 1.7, tabla 3.9, exige bits `0` para `EncodedByteAlign`
(https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf).
La ruta acotada antes los saltaba sin validarlos. La regresión de dos filas
`group3_honors_encoded_byte_alignment_between_rows` cambió un solo bit de
relleno de `0` a `1`: falló en RED y pasa tras exigir ceros antes de la
siguiente fila. Si `Rows` cierra la imagen sin `EndOfBlock`, no se requiere
relleno después de la última fila. Las 13 pruebas CCITT focales pasan; la fila
de parámetros y límites sigue parcial.

Con `Rows=0` y `EndOfBlock=false`, el decoder omitía la alineación entre filas
porque solo la aplicaba mientras `count < Rows`; así rechazaba dos filas
válidas en bytes separados. La regresión
`unknown_rows_honor_encoded_byte_alignment_between_rows` falló en RED y pasa
al validar los ceros de relleno después de cada fila de altura desconocida.
También rechaza un relleno no nulo y filas consecutivas sin alinear. La regla
corresponde a PDF Reference 1.7, tabla 3.9; CCF-04 sigue parcial.

La misma tabla 3.9 permite `Rows=0` con `EndOfBlock=false`: la altura no está
predeterminada y el filtro termina al agotarse sus datos. La ruta acotada lo
rechazaba antes de decodificar. La regresión
`unknown_rows_without_end_marker_stop_at_input_end` falló en RED y ahora cubre
una y dos filas completas, relleno EOD del byte final, entrada vacía y un byte
adicional que no puede descartarse como relleno de una fila truncada. La
terminación solo se admite después de una fila íntegra. Pasan 14/14 pruebas
CCITT focales; aún falta ampliar los vectores independientes de la matriz.

Con `EndOfBlock=false`, EOD también puede preceder a un `Rows` positivo según
PDF Reference 1.7, tabla 3.9. La prueba pública con `Rows=2` y una sola fila
completa falló en RED porque el decodificador y su reserva previa exigían dos
bytes; ahora devuelve un byte con límite exacto de uno y rechaza una segunda
fila malformada. Para `Rows=0`, la salida reserva capacidad antes de insertar
filas, respetando el límite. Con `EndOfBlock=true`, el presupuesto ya no usa
`Rows` como techo: una prueba Group 4 de dos filas con `Rows=1` pasa con 90
bytes de asignación solicitada (88 temporales + 2 de salida) y falla con 89.
CCF-04 y CCF-05 siguen parciales hasta agotar los casos del contrato.

El límite fijo de 65 535 columnas descartaba un bitmap colectivo T.88 válido
de 65 536 píxeles. Las transiciones CCITT usan ahora `u32`; el límite de
columnas representables y la reserva de scratch de 4 MiB se comprueban antes
de asignar. Un caso de tres filas Group 4 de 65 537 píxeles, codificado con
`fax` 0.3.0, alterna un píxel negro en la última columna y verifica que la
transición de la posición 65 536 sobrevive entre filas. La ruta MMR de JBIG2
contabiliza el scratch real en el presupuesto compartido; una prueba de
anchura ocho comprueba los límites exactos de 216/217 bytes. Esto amplía la
cobertura de anchuras, pero CCF-02/03 y JBG-08 siguen parciales.
El mismo tope de 65 535 se aplicaba a `Rows`; una prueba RED/GREEN con 65 536
filas Group 4 blancas de un píxel cada una comprueba que se devuelven 65 536
bytes (`80` por fila, con padding cero). El contador acepta ahora filas
representables en `u32`, sujetas al límite de salida y al presupuesto.

El extremo `GRAYMAX=0xffff_ffff` representa 2³² patrones según el campo de
cuatro bytes. La ruta acotada ya no lo clasifica como overflow sintáctico de
`u32`: calcula la cantidad y el trabajo en `u64`, consulta el presupuesto sin
cargarlo dos veces y devuelve `LimitKind::Work` antes de asignar o leer datos.
Con un presupuesto de trabajo artificialmente ilimitado, la anchura colectiva
que no cabe en el bitmap `u32` se informa también como límite de recursos. La
regresión cubre ambas salidas; no implica que se pueda materializar un
diccionario de 2³² patrones.

JBG-07: los planos MMR de halftone reservaban contextos MQ que no usan y
contabilizaban el tamaño antiguo del scratch CCITT. La ruta acotada reserva
ahora solo el scratch real (`width + 2 × (width + 2) × 4` bytes). Una prueba
de una celda y dos patrones comprueba que 672 bytes de presupuesto de
asignación fallan y 673 pasan; la carga MMR incluye una fila T.6 y EOFB.
Esta prueba verifica la contabilidad, no la matriz completa de halftone.

JBG-14/halftone: con un solo patrón no existen planos, pero la ruta reservaba
contextos MQ sin usarlos. `single_pattern_halftone_does_not_allocate_unused_mq_contexts`
falló en RED con Allocation 519; ahora 518 falla y 519 pasa. La máscara de
omisión y la composición recorrían toda la cuadrícula sin cargo de Work:
`skipped_halftone_grid_charges_mask_and_render_scans` falló en RED con límite
3; ahora 3 falla y 4 pasa para una celda fuera de la región. También se
reservan Work para el XOR de bytes empaquetados y la acumulación de índices
en cada plano; el límite MMR de una celda es 38/39. El producto de dimensiones
del grid se convierte a `usize` con comprobación antes de asignar vectores.
Las 10 pruebas focales del módulo y 53 contratos públicos JBIG2 pasan; las
demás rutas y límites de JBG-14 permanecen parciales. Pasaron también
6963/6966 pruebas de biblioteca (3 ignoradas), formato, Clippy con
`-D warnings` y `git diff --check`.
Un intento anterior de la suite completa no emitió salida durante tres minutos
y se interrumpió. La ejecución posterior, tras cargar también el costo de
separar patrones, terminó con código 0; una prueba de integración tardó 155
segundos y pasó.

JBG-14/diccionario de patrones: `decode_patterns` también copia cada píxel
del bitmap colectivo a los patrones individuales. La prueba
`pattern_dictionary_charges_collective_bitmap_split_work` falló en RED al
aceptar `max_work=10` para una fila MMR blanca de 1×1; tras reservar el área
colectiva antes de construir el diccionario, 10 falla y 11 pasa. Pasaron las
11 pruebas focales del módulo, 53 contratos públicos JBIG2 y 6964/6967
pruebas de biblioteca (3 ignoradas), además de la suite completa del paquete,
formato, Clippy con `-D warnings` y `git diff --check`.
Esta prueba cubre el costo de separación,
no todas las rutas de asignación ni todas las geometrías de JBG-14.

JBG-03/JBG-07/JBG-08: T.88 §6.2.6 prohíbe los códigos de extensión T.6,
incluido el modo sin compresión, en datos MMR de JBIG2:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items.
El decodificador CCITT compartido los admitía también en las invocaciones
JBIG2. La ruta acotada usa ahora una variante MMR que los rechaza para
regiones genéricas, diccionarios de patrones y planos halftone. Una fila T.6
con extensión válida para PDF CCITT falló en RED en la región genérica y
ahora se rechaza como `InvalidData`; el mismo flujo se rechaza en halftone y
en el diccionario de patrones.

Las invocaciones MMR JBIG2 también reservan ahora `8 × longitud codificada`
unidades de trabajo antes de leer el bloque, además del trabajo de píxeles.
Esto cubre los bucles de códigos que consumen bits sin avanzar un píxel y
mantiene el criterio usado por la ruta PDF CCITT. Una fila genérica blanca de
8 píxeles falla con `max_work=15` y pasa con 16; un plano halftone de 1×1
falla con 38 y pasa con 39 tras cobrar también XOR, acumulación de índices y
composición. La regresión de tres regiones en un presupuesto
compartido se ajustó de 83 a 99 para contabilizar dos bytes MMR adicionales
sin perder su fallo en la tercera región. El cálculo reserva el bloque completo
como cota conservadora; no mide exactamente los bits consumidos.
La prueba PDF existente conserva la aceptación de esa extensión en CCITT.

La comprobación de EOD se refinó tras la suite completa: Group 4 puede
codificar dos filas en el mismo último byte. El decoder intenta la siguiente
fila y solo interpreta hasta siete bits finales cero como relleno EOD cuando
no forman una fila válida. La suite final tras este ajuste pasa 6869 pruebas
de biblioteca, con 3 ignoradas; las 15 pruebas CCITT focales también pasan.

T.4 (07/2003), tabla 4 y tabla 5, define la extensión opcional de modo sin
compresión para líneas 2D (`0000001` seguido del selector `111`) y sus códigos
de salida: https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.4-200307-I%21%21PDF-E&lang=e&type=items.
La ruta `row_2d` reconoce ahora el selector `111`, los códigos de píxeles de
tabla 5/T.4 y el código de salida con etiqueta de color `T`; se verificó el
retorno a modo horizontal con un bitmap exacto de ocho píxeles en Group 3 y
Group 4. Los otros selectores se rechazan. La ruta Group 4 conserva el modo,
los píxeles pendientes y la etiqueta `T` entre filas; tres vectores verifican
patrones y códigos de salida que llegan al límite o lo cruzan. La entrada
T.4 desde línea 1D también funciona dentro de una fila y se valida con una
segunda fila 2D de referencia. T.4 §4.2.2 exige EOL y etiqueta entre filas;
los códigos Group 3 que desbordan la fila se rechazan. Tras el último píxel,
un código de salida sin píxeles se consume antes de EOL; si el código de salida
termina justo en el límite, `T` no altera la fila siguiente. Una prueba
RED/GREEN cubre tanto la entrada 1D como la 2D.
T.6 §2.3.1 permite concatenar patrones a través de esa frontera:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items.
Poppler rechazó los PDF temporales de prueba con `Bad two dim code (0001)`;
no se usó como oráculo positivo. La prueba actual deriva directamente de las
tablas normativas y aún requiere un decoder independiente que acepte el modo.
CCF-02 y CCF-03 siguen parciales.

Se probó además libtiff 4.5.1 con dos TIFF mínimos de 4×2: el control T.6
sin extensión se decodificó, mientras que el strip de cruce con `T6Options=2`
emitió `Fax4Decode: Uncompressed data (not supported)` y relleno de fila
prematuro. Aunque `TIFFReadEncodedStrip` devolvió dos bytes, no se aceptaron
como píxeles de referencia. El código del decoder TIFF/CCITT de
[OxideAV](https://github.com/OxideAV/oxideav-tiff/blob/master/src/ccitt.rs)
también comprueba `a0 + longitud <= width` dentro de cada segmento sin
compresión; su README anuncia la extensión, pero esa implementación no sirve
como oráculo positivo para el cruce de filas. Los TIFF de prueba y el lector
libtiff quedaron en `/tmp/issue882-libtiff-crossing` y `/tmp/issue882-libtiff-read`.
Un PDF temporal con el strip T.6 `03c801c0` del test de cruce de filas
pasó `qpdf --check`, pero Poppler 24.02.0 emitió `Bad two dim code (0001)`;
su PNG parcial no se usó como oráculo. La prueba externa de ese cruce
continúa pendiente.

La comparación adicional con `oxiarc-tiff` 0.4.2 (Apache-2.0) usa tres strips
de 16 × 4 píxeles generados con su codificador y comprobados con su decoder:
Group 3 1D, Group 3 mixto y Group 4. El decoder acotado produce para los tres
`aa55cc33f00f9966`, y los vectores quedan en
`uncompressed_rows_match_independent_tiff_encoder`. OxiArc confirma además
el código de salida exacto al límite, pero rechaza un patrón T.6 que cruza la
fila; ese caso sigue acreditado por T.6 §2.3.1 y necesita otro oráculo
independiente. Las filas CCF-02/03 permanecen parciales por el resto de la
matriz, no por esos tres strips.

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

## Avance 2026-11-22: página vacía con capacidad de color

[T.88 Amendment 3](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-201105-S%21Amd3%21PDF-E&lang=e&type=items) §7.4.8.5 exige fondo transparente si el bit 7 de Page
information está activo, con independencia del píxel predeterminado del bit 2.
Una prueba RED de página 3×2 con ambos bits activos obtuvo dos filas de negro
binario (`e0 e0`). La ruta acotada ahora devuelve `PagePixels::Color` con seis
índices y seis marcas de cobertura falsas; el límite de salida es 30 bytes y
29 bytes se rechazan. La ruta PDF rechaza esa página porque requiere salida
binaria. Las regiones genéricas coloreadas inmediatas se componen con cobertura;
las regiones genéricas binarias inmediatas con REPLACE y un caso de región
genérica intermedia coloreada seguida de refinamiento también se componen.
Otros operadores y variantes siguen pendientes; por ello JBG-11 y la fila 48
siguen parciales. Una página de color con altura desconocida y dos End of
stripe pasa como 8×4 transparente; el límite de 159 bytes rechaza sus 160
bytes de salida.

Una región genérica MMR de 2×1 con `COLEXTFLAG=1`, operador REPLACE e ID 4
produce un píxel rojo cubierto y otro transparente. Otra región con ID 32
resuelve el primer valor de una paleta 54 referida. Una región blanca REPLACE
borra el píxel rojo anterior y deja cobertura falsa. Un vector de tres regiones
coloreadas conserva rojo y azul en píxeles vecinos, y después borra solo el
rojo con una región blanca de un píxel; compara paleta, índices y cobertura.
Pruebas negativas rechazan
la falta del bit 7 de página, otro operador y la ausencia del bit 3 de color
en la cabecera standalone; una longitud indeterminada también se rechaza
porque no delimita el ID final de primer plano. Faltan las regiones genéricas coloreadas
intermedias y un oráculo diferencial de color.

La sección final de texto coloreado se analiza según T.88 Amendment 3
§6.4.12 y T.45 §2.1: se comprueba el largo que incluye el campo final de
cuatro bytes, NCOMP=1, COMPLEN=1, NVALS igual a instancias, runs de uno/tres
bytes, ausencia de residuos y límites de Allocation/Work. Un segmento público
de texto con un símbolo y sección T.45 válida devuelve un píxel rojo cubierto;
otro resuelve una paleta 54 referida y rechaza la falta de esa referencia.
NVALS distinto y un ID sin paleta se rechazan. La composición de dos símbolos
con colores distintos y reemplazo de cobertura se comprueba en el motor de
texto. La búsqueda de cada ID en paletas referidas carga el recorrido al
presupuesto de trabajo, con prueba de límite exacto y uno menos. Aún falta un
oráculo diferencial de color y la extensión de color intermedia.

JBG-12/color de texto: [T.88 Amendment 3 §7.4.16.1.3](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-201105-S%21Amd3%21PDF-E&lang=e&type=items)
admite componentes de paleta de 1, 2 y 4 bytes; §7.4.1.5 exige REPLACE como
operador externo si `COLEXTFLAG=1`. El contrato público
`t45_colour_text_resolves_referred_palette_through_public_decoder` conserva
ahora muestras RGB `U8([12,34,56])`, `U16([0x1234,0x5678,0x9abc])` y
`U32([1,2,3])` a través de una paleta 54 referida, con el mismo píxel cubierto.
`t45_colour_text_instance_renders_through_public_decoder` rechaza el operador
externo OR con `InvalidData`. Pasan 57 contratos públicos JBIG2, formato,
Clippy con `-D warnings` y `git diff --check`. Siguen
pendientes un oráculo cromático externo y la semántica de color de texto
intermedio refinado.

Un contrato público adicional colorea las cuatro instancias de texto del
segmento 18 de T.88 Annex H con IDs T.45 `4, 6, 5, 9`. Annex H §H.1 sitúa
esas instancias en x=0, 8, 16 y 23; la tercera usa refinamiento 5×8. La
cobertura de los 37×8 píxeles coincide con el bitmap de Annex H extraído con
Poppler, tras invertir la polaridad de muestras PDF (0=negro visible), y los
índices coinciden con cada banda de instancia. Esto comprueba la colocación,
el refinamiento y la asignación por instancia de extremo a extremo; aún no es
un oráculo externo que decodifique la extensión cromática.

JBG-05/REFCORNER: el segmento 3 del subset Huffman de Annex H contiene
flags big endian `0c09`. Los bits 4–5 del byte **61** codifican las
esquinas, 0=BOTTOMLEFT, 1=TOPLEFT, 2=BOTTOMRIGHT y 3=TOPRIGHT según
T.88 §7.4.3.1.1. Al variar solo esos bits, `jbig2dec` 0.20 y
`pdfimages` de Poppler 24.02.0 coinciden con la ruta acotada en los
448 bytes de cada caso. Los SHA-256 para las esquinas 0/1/2/3 son
`975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4`,
`868bea19bbbaa660c781ad1ecd844aa1f5bb986b1f0d7ad0586da09c25d27cd2`,
`975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4` y
`868bea19bbbaa660c781ad1ecd844aa1f5bb986b1f0d7ad0586da09c25d27cd2`.
Las parejas 0/2 y 1/3 producen el mismo bitmap por las reglas normativas
de CURS: en modo no transpuesto, TOPRIGHT/BOTTOMRIGHT adelantan CURS en
`WI−1` antes de colocar y TOPLEFT/BOTTOMLEFT lo hacen después. El adelanto
y el desplazamiento del punto de referencia se compensan, dejando las
mismas coordenadas y el mismo CURS para la instancia siguiente. La prueba
conserva ambos valores de flags. Los streams derivados viven en `/tmp`; el contrato
`huffman_text_reference_corners_match_jbig2dec_and_poppler` muta el
fixture base.

JBG-05/SBDSOFFSET: variar los bits 12–13 de los flags big endian
mediante el byte alto 60 produce offsets `3, 7, 11, 15`, manteniendo
REFCORNER=0. `jbig2dec` 0.20, Poppler 24.02.0 y la ruta acotada
coinciden en los cuatro bitmaps de 448 bytes, con SHA-256
`975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4`,
`e1374263c58dc4eb5ca2cd38ae63b4ba773b91e4057418bd79d081fe62aa9a5c`,
`155ddfd98dab0eb1cd2434e9f300be13dbe6e0081350c58f844039b39635bc4d` y
`720723937179b4a18528ba97ff7ef6f85ef5ed5b7823ef9b603f9da4587196d6`.
El contrato `huffman_text_sbdsoffset_variants_match_jbig2dec_and_poppler`
comprueba esos cuatro valores; esta es la interpretación correcta de la
mutación inicial del byte 60.

El contrato `huffman_text_signed_sbdsoffset_matches_jbig2dec` amplía esa
matriz a `−16, −8, −1, 0`, codificados en los cinco bits con signo.
`jbig2dec` y la ruta acotada coinciden en 448 bytes con SHA-256
`cd09fcf58f068b36f246c46d077ea66d84b4c4703d5091783864ec29213e6d79`,
`6de6a65d5c50a02176a2b274ba3067f6cbf32edd1ec297894a1e85e8ee731f31`,
`b3d1ea6732419963d969e1409df9de4a247e7d0eb4bcff8942b26df60e0472ad` y
`4c2b3087dd504ef84986ed36748a06ba26bd6d2a83593dbccfe9e2b5755413c5`.
Poppler coincide en −16, −1 y 0; para −8 difiere en cinco bytes
(SHA-256 `38fc2211b9b49a14a791a4bb76130a3470001446bbbd0b9fd9cbff879730371e`).
Ese caso no se usa como consenso diferencial.

JBG-05/TRANSPOSED: el bit 6 también está en el byte **61**. Con ese bit
activo, `jbig2dec` y la ruta acotada coinciden para las cuatro esquinas;
los SHA-256 son `02127a2cf88d7c4a14325256ee09c05716d88c887f08e1b94e780a2bedb613de`,
`02127a2cf88d7c4a14325256ee09c05716d88c887f08e1b94e780a2bedb613de`,
`cd09fcf58f068b36f246c46d077ea66d84b4c4703d5091783864ec29213e6d79` y
`cd09fcf58f068b36f246c46d077ea66d84b4c4703d5091783864ec29213e6d79`.
Poppler difiere en los cuatro casos y advierte `Invalid JBIG2 combine`
en las esquinas 1/3; no se usa como oráculo positivo para estas variantes.
T.88 §6.4.5 especifica los ajustes de CURS y las coordenadas transpuestas.
En modo transpuesto, las parejas 0/1 y 2/3 coinciden por la compensación
correspondiente de CURS con `HI−1`. JBG-05 sigue parcial por
otras combinaciones de texto, tablas y operadores.

JBG-05/LOGSBSTRIPS y CURT: a partir de `huffman-export-first-page.jb2`,
el contrato `huffman_text_strip_sizes_and_within_strip_offsets_match_two_oracles`
recodifica un segmento de texto Huffman de una instancia con
LOGSBSTRIPS=0/1/2/3 (tamaños 1/2/4/8) y CURT=0/1/2/3. Reconstruye
la longitud del segmento y los bits de CURT antes del ID; cambiar solo
el flag desalineaba el flujo y `jbig2dec`/Poppler lo advertían, por lo
que esas mutaciones no se usan como positivos. Los cuatro streams
recodificados son aceptados sin aviso por `jbig2dec` 0.20 y
`pdfimages` de Poppler 24.02.0, que entregan las filas nativas 6×6
`f0 88 88 88 f0 80`, `00 f0 88 88 88 f0`, `00 00 f0 88 88 88` y
`00 00 00 f0 88 88`. La ruta pública acotada coincide byte a byte.
El caso LOGSBSTRIPS=0 reproduce el fixture base; los otros tres se
derivan en la prueba sin incorporar streams externos al repositorio.
El caso de una instancia por stream no cubre el avance DS ni el salto
entre strips; el vector siguiente comprueba ambos.

JBG-05/varias instancias: desde el mismo fixture Huffman se construyó
un texto 12×12 con LOGSBSTRIPS=2, dos instancias en el primer strip
(CURT=0 y 1, DS=1) y una en el segundo (DT=1, CURT=0). El bitstream
Huffman `00 00 a4 00 08` incluye los OOB de fin de strip; se actualizan
SDNUMINSTANCES=3, dimensiones y longitud del segmento. `jbig2dec` 0.20
y `pdfimages` de Poppler 24.02.0 coinciden en los 24 bytes nativos
`f000 8f80 8c40 8c40 f440 8f80 8c00 8c00 f400 8000 8000 8000`
(SHA-256 `e515767d22b2fd0aba651c97ccbb6985cb96270b47779db8a9baf136ba8b2af4`).
`qpdf --check` acepta el PDF derivado. El contrato
`huffman_text_multiple_instances_cross_strip_boundary_match_two_oracles`
reconstruye el stream desde el fixture base y compara el bitmap exacto
de la ruta acotada. Al activar TRANSPOSED en ese mismo segmento,
`jbig2dec` y Poppler vuelven a coincidir, sin advertencias, en los
24 bytes `ff00 8880 8880 8880 ff00 8800 8800 8800 7800 4400 4400 4400`
(SHA-256 `e4df46533118303f7ca080989ca17929ee10853a6b2820529665db2ce84e363f`).
La ruta acotada coincide y `qpdf --check` acepta el PDF derivado.
El mismo vector sirve de base para la matriz de operadores siguiente.

JBG-05/SBCOMBOP: sobre ese texto con solapamiento se variaron los bits 7–8
de los flags big endian para OR, AND, XOR y XNOR, tanto horizontal como
TRANSPOSED. `jbig2dec` 0.20 y Poppler 24.02.0 aceptan los ocho PDF/streams
derivados sin avisos y coinciden en los 24 bytes de cada bitmap. El contrato
`huffman_text_multiple_instances_cross_strip_boundary_match_two_oracles`
conserva los ocho SHA-256 y los compara con la ruta pública acotada.
AND produce 24 bytes cero en ambas orientaciones; XOR y XNOR distinguen
los símbolos superpuestos. Esta evidencia cubre los cuatro operadores
internos en este escenario, pero faltan otras tablas y regiones
aritméticas para cerrar JBG-05.

JBG-05/SBDEFPIXEL: el bit 9 de esos mismos flags se activó para iniciar
la región de texto con unos. `jbig2dec` y Poppler coincidieron, sin
avisos, en los ocho bitmaps de 12×12 resultantes de OR/AND/XOR/XNOR
por dos orientaciones. El contrato conserva sus ocho SHA-256 y verifica
los 24 bytes de cada salida acotada, incluidos los cuatro bits de
relleno a cero por fila. Con OR, ambos casos entregan doce filas `fff0`;
con los demás operadores se observan los cambios en símbolos y zonas
no cubiertas. La matriz cubre SBDEFPIXEL=0/1 en este escenario Huffman;
JBG-05 aún necesita variantes aritméticas, tablas y semántica de
refinamiento más amplia.

JBG-05/tablas estándar FS/DS/DT: el contrato
`huffman_text_all_standard_fs_ds_dt_selectors_match_two_oracles`
recodifica el texto de tres instancias para las 18 combinaciones de
FS=B.6/B.7, DS=B.8/B.9/B.10 y DT=B.11/B.12/B.13. Usa FS=0, DS=1,
DS=OOB y DT=1 con los códigos de cada tabla, actualiza el campo de
selectores y la longitud del segmento. `jbig2dec` 0.20 y Poppler
24.02.0 aceptaron sin aviso los 18 streams/PDF y coincidieron en el
bitmap de 12×12 (SHA-256
`e515767d22b2fd0aba651c97ccbb6985cb96270b47779db8a9baf136ba8b2af4`).
La ruta pública acotada reproduce los 24 bytes en cada caso. Esta
evidencia cubre la selección de las nueve tablas estándar para esos
valores, no el rango completo de cada tabla ni los roles de refinamiento.
JBG-05 sigue parcial.

JBG-05/selectores de refinamiento: el contrato
`huffman_text_refinement_delta_selectors_match_poppler_pixels` deriva
del fixture `refinement-negative-delta-0` las 16 combinaciones de
RDW/RDH/RDX/RDY=B.14/B.15. Los valores son −1/1/−1/1; cada variante
recodifica los cuatro prefijos de tres bits, actualiza los selectores
y conserva el stream aritmético de refinamiento. Poppler 24.02.0
acepta sin avisos los 16 PDF y entrega los mismos 20 bytes de samples
(SHA-256 de bitmap nativo
`1359db6019ff58b358c257cfb401a37e6f37605e5fa2d520492b0c0dc9f467dc`);
la ruta pública acotada coincide. `jbig2dec` 0.20 rechaza incluso el
fixture base con `unpopulated huffman table entry`, así que no se
presenta esta matriz como consenso diferencial ni como cierre de
conformidad de los roles de refinamiento. Falta un segundo oráculo
conforme y otros valores de delta.

La hipótesis de que `jbig2dec` rechazaba ese fixture solo por tener una
tabla incompleta de un símbolo no se confirmó: una copia temporal con
dos símbolos exportados también produjo `unpopulated huffman table entry`.
El diagnóstico bajo GDB quedó impedido por `ptrace` del sandbox. No se
infiere de ese fallo que el fixture sea inválido ni que `jbig2dec` tenga
un bug específico; el segundo oráculo sigue pendiente para esa familia.

JBG-05/texto aritmético refinado: el segmento 18 original de Annex H
sí es aceptado por `jbig2dec` 0.20 y Poppler 24.02.0. El contrato
`arithmetic_refined_text_operators_and_default_match_two_oracles`
varía SBCOMBOP=OR/AND/XOR/XNOR y SBDEFPIXEL=0/1 en sus flags
big endian `8c12`. Ambos decodificadores coinciden, sin avisos, en los
ocho bitmaps de 37×8; la ruta acotada reproduce los ocho SHA-256 del
test y deja en cero los tres bits de relleno por fila. El caso contiene
una instancia refinada entre las cuatro del segmento, pero no cubre
otras geometrías o plantillas de refinamiento. JBG-05 continúa parcial.

JBG-05/REFCORNER en texto aritmético refinado: desde ese mismo segmento
de Annex H se derivaron las cuatro esquinas con y sin TRANSPOSED.
`jbig2dec` 0.20 y la ruta acotada coinciden en los ocho bitmaps de
37×8. Poppler 24.02.0 coincide en los cuatro casos no transpuestos;
para los cuatro transpuestos extrae una imagen vacía y en las esquinas
1/3 advierte `Invalid JBIG2 combine`. Los ocho SHA-256 de `jbig2dec`
están en `arithmetic_refined_text_corners_and_transposition_match_jbig2dec`.
La equivalencia entre parejas de esquinas sigue la compensación de
CURS de T.88 §6.4.5. Las cuatro variantes transpuestas no se presentan
como consenso diferencial con Poppler; JBG-05 permanece parcial.

Los 32 valores de la paleta predeterminada se cotejaron con la tabla AMD3-3
de T.88 Amendment 3. En el ID 16 la columna RGB impresa discrepa de su
hexadecimal; se usa `#ffa500`, que coincide con el nombre Orange y con CSS.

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

La comprobación diferencial de `F01_200_TT9/TT10` sí proporciona dos casos
positivos para la ruta JBIG2 existente: los originales standalone omiten EOF;
en copias temporales se añadió el segmento de cierre válido número 3/tipo 51,
y `decode_file` produjo en ambos 1728 × 2339 píxeles que coinciden byte a byte
con los BMP de referencia. `jbig2dec` 0.20 produjo el mismo bitmap en PBM;
TT10 advirtió sobre el marcador de terminación. Los originales y salidas
siguen fuera del repo por licencia no verificada. Esto aumenta la evidencia
diferencial, pero no completa ninguna fila normativa de la matriz.

JBG-03: T.88 Amd. 2 §10 exige el bit 2 de la cabecera standalone cuando
algún segmento genérico usa los 12 píxeles adaptativos de `EXTTEMPLATE`:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200306-S%21Amd2%21PDF-E&lang=s&type=items.
La ruta acotada aceptaba el segmento con ese bit desactivado. Una prueba
RED/GREEN envuelve el fixture embebido de plantilla extendida en un archivo
secuencial: flags `3` se rechazan y flags `7` decodifican la página de 1×1.
Los streams embebidos carecen de cabecera de archivo y conservan su cobertura
existente. El contrato JBG-08 se corrigió: Amd. 2 amplía la plantilla genérica,
no la sintaxis del diccionario de patrones.

CCF-03: se amplió el corpus reproducible de libtiff 4.5.1 con 16 strips
Group 4 de 12 filas. Cubre anchos de 1 a 127 píxeles, incluidas filas blancas,
negras, alternas, de bordes y de patrones variables. Los 80 casos totales
(64 Group 3 y 16 Group 4) se generan con
`tests/fixtures/issue882/generate_ccitt_group3_libtiff.c`; el fixture de texto
tiene SHA-256 `1107556e14ea20954f430c8a0ab0a2bbe303d35ece453dc579e479243c518933`.
El decoder coincide byte a byte con las 16 salidas Group 4 tanto con `Rows=12`
como con `Rows=0` y `EndOfBlock=true`, consumiendo EOFB. Esta muestra amplía
la comparación independiente de modos T.6, pero no cubre todas las variantes
de extensión sin compresión ni cierra CCF-03.

JBG-11: T.88 §7.4.8.6 define el tamaño de una stripe como la distancia entre
coordenadas de sus filas finales, tomando 0 para la primera:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items.
La ruta acotada calculaba `y + 1` para la primera y rechazaba un marcador
válido con `y=max_stripe_size`. Una regresión falló en RED y ahora acepta ese
límite en páginas con altura conocida y desconocida; `y=max+1` sigue
rechazado. Las demás variantes de stripes y composición mantienen JBG-11
parcial.

JBG-11/color: T.88 Amd. 3 §7.4.8.5 define el bit 7 de página como permiso
para *posibles* segmentos coloreados, no como obligación de colorear cada
región; el fondo de esa página es transparente:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-201105-S%21Amd3%21PDF-E&lang=e&type=items.
La ruta rechazaba una región genérica binaria inmediata con REPLACE en esa
página. La regresión falló en RED; ahora su primer plano aparece negro y su
fondo transparente. Otra prueba compone rojo, azul y después una región
binaria REPLACE: el píxel negro sobrescribe al rojo y el blanco despeja el
azul. La misma representación acepta ahora halftone tipos 22/23, texto
tipos 6/7 y refinamiento tipos 42/43 binarios inmediatos con REPLACE.
El caso halftone
MMR 2×1 falló en RED y ahora devuelve cobertura `[false,true]`. El generador
`generate_jbig2_mmr_halftone_oracle.py colour_capable` crea un stream con
SHA-256 `b225f4f35c25bf03b461094d53563312d05f7783e6209ac671d8232f3404cbc9`
y PDF con SHA-256
`572a573020bbdab9cfe163f576620ee15e8df073a2df7e003de66af89f892a80`.
`qpdf --check` pasa; Poppler 24.02.0 extrae PNG 2×1 con sample `0xbf`,
equivalente a blanco, negro. El modo `colour_capable_immediate` cambia solo
el tipo 23 a 22, produce PDF con SHA-256
`a7ed15891ebd42be7376f525767fb6ed1b2355222930aaba21771c979fb8e134`
y Poppler extrae PNG idéntico. `jbig2dec` 0.20 rechaza el bit de color como
NYI, así que este caso carece de segundo oráculo cromático. Los otros dos
contratos usan máscaras binarias previas con oráculo Poppler. Otros
operadores y variantes de color intermedio siguen pendientes. Pasan 61
contratos públicos JBIG2 y 6971/6974 pruebas de biblioteca (3 ignoradas),
formato, Clippy con `-D warnings` y `git diff --check`.

JBG-04/color: la región genérica intermedia 36 con `COLEXTFLAG` retenía solo
su bitmap binario y se rechazaba antes de que un refinamiento 42 pudiera usar
el buffer auxiliar. La ruta guarda ahora el color del primer plano junto al
bitmap y lo transmite al refinamiento que consume el buffer. Un fixture
derivado del oráculo auxiliar existente conserva el píxel rojo tanto en el
stream embebido como en un archivo secuencial con capacidad de color. Si la
cabecera standalone omite esa capacidad, falla; si el buffer no se consume,
también falla. La retención de color a través del refinamiento se infiere de
la semántica de buffers auxiliares de T.88 §8.2 y del primer plano de Amd. 3
§6.2.7; falta un oráculo cromático independiente. El tipo 4 intermedio de
texto coloreado y el resto de variantes de refinamiento siguen pendientes.

La edición integrada de [T.88 (08/2018)](https://www.itu.int/rec/T-REC-T.88-201808-I/en)
se obtuvo del ZIP oficial de ITU (SHA-256
`e2a3c458c4d28d5a835c0815fd9b23e197dbc1b83fe81d8e8b2ac413d8f22f`).
Su §8.2, pasos 5 b), d) y e), confirma que una región intermedia crea un
buffer auxiliar, que un refinamiento puede consumirlo y dibujarlo, y que un
refinamiento intermedio sustituye su bitmap conservando el buffer. La edición
integrada tampoco expresa una regla cromática separada para el refinamiento;
por eso el traspaso del color del primer plano sigue clasificado como
inferencia y requiere un oráculo independiente antes de cerrar JBG-04/color.

El corpus de conformidad del mismo ZIP se contrastó localmente con la ruta
bounded y con Artifex `jbig2dec` 0.20: `codeStreamTest1_TT2.jb2` (SHA-256
`ea78ede485450ad3e5a2274ce05f81d9763ad232651642057c00b9b131cab493`)
falla en ambos por un código MMR inválido; `codeStreamTest2_TT6.jb2` (SHA-256
`e53dbbbc54b71e8f873c767a2e321444c26a245728007e4842c8746933df1bad`)
produce `ExportRun=-5` en bounded y un desbordamiento de símbolos exportados
en `jbig2dec`. T.88 §6.5.8.2 declara `EXRUNLENGTH` sin signo. El software de
muestra de ITU codifica dos valores IAEX cero en estas rutas y el decoder lee
dos valores IAEX pero no los aplica a las exportaciones
(`Jbig2ENC.cpp`, `Jbig2DEC.cpp` del mismo ZIP); por ello su BMP no valida esos
runs. `codeStreamTest3_TT8.jb2` (SHA-256
`04e7837975421075d23116584c82520dc011198e3cfbb2eeb3e01fada5d6b30b`)
también produce `ExportRun=-5` en bounded; `jbig2dec` detiene la página antes
por color no implementado. Los tres permanecen en `/tmp`, fuera del repo, y
son oráculos contradictorios o incompletos, no cambios justificados al
decoder.

JBG-02/IAEX, auditoría de seis archivos del mismo ZIP: TT3, TT4 y TT7
declaran `SDNUMEXSYMS=3` y `SDNUMNEWSYMS=3`; TT5, TT6 y TT8 declaran
`2` y `2`. En todos, el primer diccionario es el segmento 1, tipo 0, con
flags `0000` (aritmético, sin refinamiento). Para TT3, SHA-256
`23341708b770936cd199bbfa7a4f7be41b7b0257b38532a3e678710bac46012b`.
La rama aritmética sin refinamiento de
`JBIG2_SampleSoftware-A20180829/source/Jbig2ENC.cpp` codifica exactamente
dos valores `MQ_EncInteger(0, ..., IAEX)` y termina el bloque MQ. T.88
§6.5.10 exige repetir los runs hasta que `EXINDEX=2` o `3`; dos runs cero
dejan `EXINDEX=0`. El decoder de muestra lee esos dos valores y no los usa para
exportar (`Jbig2DEC.cpp`), así que el BMP del ZIP no demuestra conformidad
de IAEX. La relación entre el código y los seis archivos se infiere del
paquete y sus cabeceras; no se trazaron los bits MQ de cada archivo. En la
comparación local de TT3, `jbig2dec` 0.20 produjo un PBM 64×56
sin error (SHA-256
`ff3af5d2ad50b984ef6cf597ccde05bb06d29a659340da8bccb67e34b37214dd`),
pero su raster difiere del BMP del ZIP (SHA-256
`5c5b7942f62f400ec7a87632ceed2cb40da1e8b909fb4cd175f8f7470fbd575e`).
No se usaron los seis archivos originales como oráculos positivos de exportación ni
se modificó el decoder por ellos. Los datos y salidas permanecen fuera del
repositorio por licencia no verificada.

JBG-02/IAEX, reparación diferencial temporal de TT3 y TT4: se recompiló el
codificador de muestra con el segundo run IAEX igual a
`SDNUMEXSYMS=3` (primero `0`). Frente al TT3 del ZIP, el bloque MQ cambia
solo el byte de offset 90 de `7f` a `27`; TT4 tiene el mismo cambio. Las
cabeceras originales tampoco
retienen el diccionario (offset 48) ni hacen que la región de texto lo
referencie (offset 97); se corrigieron ambos campos, se insertó el ID 1 de
referencia y se agregó el segmento `End of File` número 5. El script
`tests/fixtures/issue882/repair_t88_symbol_oracles.py` reproduce y verifica
esas transformaciones desde el ZIP externo; los streams reparados tienen
SHA-256 `e43a4b52708eb0b8fe8e4bdbfaddf80c5c4995d3b863341b6f547025003d77a9`
(TT3) y `23d7d6cc8d6e9969c5eb482755c7b0e6a081e0e3d421a9025a8bf7dff5e13032`
(TT4). `decode_file` devuelve en ambos una página 64×56 con 448 bytes
nativos, SHA-256
`975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4`.
Esos bytes coinciden con los BMP del ZIP al invertir su orden de filas y con
los PBM de `jbig2dec` 0.20. Este último avisa de un posible marcador de
terminación MQ, así que la coincidencia de píxeles no demuestra conformidad
de todo el stream. Los streams reparados permanecen fuera del repositorio por la
licencia no verificada de los datos de conformidad; el script solo contiene
la transformación y los hashes.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/repair_t88_symbol_oracles.py /tmp/issue882-t88-conformance.zip TT3 /tmp/issue882-TT3-reproduced.jb2
python3 oxidize-pdf-core/tests/fixtures/issue882/repair_t88_symbol_oracles.py /tmp/issue882-t88-conformance.zip TT4 /tmp/issue882-TT4-reproduced.jb2
jbig2dec -o /tmp/issue882-TT3-reproduced.pbm /tmp/issue882-TT3-reproduced.jb2
jbig2dec -o /tmp/issue882-TT4-reproduced.pbm /tmp/issue882-TT4-reproduced.jb2
```

TT5 requiere además una corrección distinta. Su segundo diccionario declara
refinamiento (flags `0002`) con el primer píxel adaptativo RA1 en `(0,0)`.
T.88 §6.3.5.3 excluye explícitamente el píxel actual de la posición de RA1.
Una copia temporal codificada con IAEX corregido y referencias/retención
añadidas falla en `decode_file` con “invalid refinement template or adaptive
pixels”; `jbig2dec` 0.20 informa “adaptive template pixel is out of field”.
Se reencodó con RA1 `(-1,-1)` mediante `-rATX1/-rATY1`; la rama de
refinamiento de `Jbig2ENC.cpp` deja comentada la emisión OOB de `IADW`
(fin de clase de altura). En esa copia, `jbig2dec` avisa que falta OOB y que
exporta más símbolos de los disponibles; `decode_file` devuelve “invalid
symbol width or excess symbol”. Cambiar solo las coordenadas del stream
original alteraría sus contextos MQ. TT5 sigue sin ser un oráculo positivo
de refinamiento. También se activó temporalmente la llamada OOB comentada
en el codificador y se recodificó: cambiaron dos bytes MQ, pero ambos
decodificadores siguieron informando falta de fin de clase/símbolo excesivo.
La causa restante en la secuencia de agregación/entropía requiere análisis;
no se aceptó ninguno de esos outputs como oráculo positivo.

JBG-02/JBG-03, reparación diferencial temporal de TT7: la rama aritmética
sin refinamiento vuelve a cambiar el byte IAEX de offset 90 `7f`→`27`, y
se aplican retención, referencia de texto y EOF como en TT3/TT4. Además,
T.88 Amd. 2 exige el bit 2 de la cabecera standalone para la región
genérica de 12 píxeles adaptativos; el archivo original lo omite. El modo
`TT7` de `repair_t88_symbol_oracles.py` lo activa. Stream reparado SHA-256
`b8cc3c15fd7c1f15b979b9ccb83d27616028f1bfe300363043c1d4bfff5868a2`.
`decode_file` produce 64×56/448 bytes nativos SHA-256
`975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4`,
idénticos al BMP del ZIP tras invertir filas. `jbig2dec` 0.20 rechaza
el bit de 12 AT como no implementado, por lo que este caso tiene un solo
oráculo externo de píxeles. No se incorporan los datos del ZIP al repo por
licencia no verificada.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/repair_t88_symbol_oracles.py /tmp/issue882-t88-conformance.zip TT7 /tmp/issue882-TT7-reproduced.jb2
```

JBG-04/color, auditoría temporal de `codeStreamTest3_TT8.jb2`: el
diccionario aritmético tiene el mismo defecto IAEX y las referencias de
texto faltan. Tras recodificar IAEX `[0,2]`, añadir retención/referencia,
declarar color en la cabecera standalone y usar `REPLACE`, la ruta pública
llega a la sección de color T.45 y la rechaza porque su cabecera es
`NCOMP=3`, `COMPLEN=1`. T.88 §6.4.12.2 restringe los IDs de paleta de texto
a `NCOMP=1`, `COMPLEN=1`; por tanto el BMP de TT8 no valida esta ruta
normativa. No se relajó esa comprobación ni se incorporó el stream
temporal al repositorio. Sigue pendiente un oráculo cromático externo
conforme para texto.

La sonda reproducible `probe_t88_colour_oracle.py` reemplaza los cinco
triples RGB directos de la sección T.45 por cinco IDs `32..36` y un segmento
de paleta RGB de tipo 54, además de corregir IAEX, referencias, retención,
flags y EOF. El stream temporal resultante (SHA-256
`0a3b77cb760074e591d7c87d8de800befda494fa904eac14682eacee97ba098e`)
supera la comprobación de NCOMP/COMPLEN, pero la ruta acotada rechaza
`RefineFlag integer -3806 exceeds its declared field range`. Una segunda
variante temporal sin color, con la misma carga entrópica de texto (SHA-256
`7a4d04fcabf8df1fa1c001a56feb67a134594312f3c6eb4ce3bc7410b68db584`),
falla en `jbig2dec` 0.20 con `reference image dimensions negative` en el
segmento de texto 2. TT8 sigue sin ser oráculo positivo del texto coloreado.
El BMP de muestra normalizado a RGB superior-inferior tiene SHA-256
`cba2f29e3c2db55d60fe7f37eb66e47f9bf00b701782a2f2d528c292f234b89d`;
no se usa como expectativa de una decodificación que ambos caminos rechazan.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/probe_t88_colour_oracle.py /tmp/issue882-t88-conformance.zip /tmp/issue882-TT8-colour.jb2 /tmp/issue882-TT8-reference.rgb /tmp/issue882-TT8-bilevel.jb2
/tmp/jbig2dec-0.20/jbig2dec -o /tmp/issue882-TT8-bilevel.pbm /tmp/issue882-TT8-bilevel.jb2
```

[PDF Reference 1.7 §3.3.6](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf)
exige que `JBIG2Decode` en PDF entregue imagen monocroma y omita cabecera de
archivo, `End of Page` y `End of File` en sus streams. La ruta PDF que rechaza
salida coloreada y cierra la página al final del stream sigue ese contrato;
no se cambió para aceptar marcadores standalone en PDF.

CCF-04: en recuperación Group 3 con `EndOfLine=true` y
`EncodedByteAlign=true`, `next_eol` continuaba desde la fila dañada hasta el
primer patrón EOL, aunque terminara fuera del límite de byte. Después, la
validación de alineación rechazaba la siguiente fila sin intentar el EOL
alineado posterior. Ahora la búsqueda descarta candidatos cuyo bit final no
termina el byte. La prueba
`damaged_row_skips_unaligned_eol_before_aligned_resynchronization` ejercita
un EOL desalineado seguido de uno alineado y comprueba las tres filas exactas;
pasaron los 40 tests focales de `ccitt_bounded`. La fila CCF-04 permanece
parcial por las demás combinaciones y oráculos pendientes.

CCF-04, RTC tras daño: el filtrado de EOL desalineados anterior descartaba
también el primer EOL de un RTC completo; el buscador tomaba el segundo y
perdía el marcador de fin de bloque. `next_eol` acepta ahora un candidato
desalineado únicamente si desde ese punto se verifica el RTC completo para
el `K` activo. `damaged_aligned_row_resynchronizes_at_unaligned_rtc` falló en
RED por exceso del límite de filas, pasa con la corrección y rechaza un RTC
truncado. Pasaron los 41 tests focales CCITT. Esto no demuestra todavía todas
las variantes de CCF-04.
La biblioteca completa pasó 6953/6956 pruebas (3 ignoradas), junto con
formato, Clippy `--lib --tests -D warnings` y `git diff --check`.
Una regresión adicional,
`damaged_mixed_group3_row_resynchronizes_at_unaligned_rtc`, verifica la misma
resincronización con `K=2` y los seis EOL etiquetados del RTC mixto; compara
las dos filas exactas y rechaza el marcador truncado. La ruta corregida
ya aceptaba este caso; la prueba aumenta la evidencia de CCF-04 sin cerrarla.

JBG-02/JBG-04: [T.88 §7.3.1](https://www.itu.int/rec/T-REC-T.88-201808-I/en)
exige que el refinamiento intermedio tipo 40 se refiera a exactamente una
región intermedia; los tipos inmediatos 42/43 admiten cero o una referencia.
`intermediate_refinement_requires_exactly_one_intermediate_reference`
falló en RED por aceptar cero referencias. El validador separa ahora los
tipos y conserva las referencias válidas a 4/20/36/40. El fixture y el
contrato públicos que usaban el tipo 40 sin referencia se corrigieron a
36 → 40 → 42, con selección reordenada y rechazo de geometría distinta.
El PDF generado pasa `qpdf --check`; Poppler 24.02.0 devuelve `P4`, 1×1,
raster `0x80`, igual que la ruta pública PDF invertida (`0x7f`).

JBG-11: T.88 §7.2.6 exige una página 1 en archivos standalone. La prueba
`standalone_requires_page_number_one` falló en RED porque un archivo válido
en sintaxis con solo página 2 devolvía `Ok`. Ahora `decode_file` lo rechaza
al cerrar; el caso con segmentos de página 2 almacenados antes que los de
página 1 sigue aceptado y ordenado por número. La ruta de stream embebido
conserva su numeración propia. Pasaron 56 tests focales JBIG2 y 44 contratos
públicos; la matriz JBG-02/04/11 permanece parcial.
La biblioteca pasó 6956/6959 pruebas (3 ignoradas), formato, Clippy
`--lib --tests -D warnings` y `git diff --check`.

JBG-02: el contrato público `generic_refinement_segments_decode_against_the_page_buffer`
reconstruye ahora explícitamente el antiguo stream con tipo 40 huérfano y
exige el error de referencias antes de probar la cadena válida. Pasaron los
44 contratos públicos JBIG2.

JBG-14: `finish_document` ordenaba las páginas sin cargar el costo de la
ordenación al presupuesto compartido de trabajo. La prueba
`final_page_sort_charges_shared_work_budget` falló en RED con dos páginas y
límite 1; ahora se reservan dos unidades antes del sort, de modo que límite
1 falla y límite 2 conserva el orden `[1, 2]`. Pasaron 57 tests focales
JBIG2, 44 contratos públicos y 6957/6960 pruebas de biblioteca
(3 ignoradas), además de formato, Clippy `--lib --tests -D warnings` y
`git diff --check`. La fila JBG-14 sigue parcial porque el
presupuesto de otras fases requiere revisión exhaustiva.

JBG-14: el cierre de páginas binarias con ancho no divisible por ocho recorría
las filas para limpiar bits de relleno sin cargar ese trabajo. La prueba
`final_bilevel_row_padding_charges_shared_work_budget` falló en RED: una
página negra de 1×2, con límite de trabajo 1, devolvía `Ok`. Ahora se cargan
dos unidades antes de recorrer las dos filas; límite 1 falla y límite 2
devuelve `[0x80, 0x80]`. El caso previo de refinamiento 1×1 aumentó su
frontera exacta de trabajo de 58 a 59. Pasaron 58 tests focales JBIG2,
44 contratos públicos, 6958/6961 pruebas de biblioteca (3 ignoradas) y
formato, Clippy `--lib --tests -D warnings` y `git diff --check`.
JBG-14 continúa parcial.

Antes del ajuste JBG-14/halftone se ejecutó la suite completa del paquete con
`cargo test --offline --jobs 1 -p oxidize-pdf --features compression --quiet`:
terminó con código 0 e incluyó tests de biblioteca, integración y
documentación. Es evidencia de regresión para ese estado; no cierra
por sí sola las filas parciales de la matriz de conformidad ni sustituye los
oráculos diferenciales pendientes.

JBG-07/JBG-08: se aisló del fixture Annex H existente la información de
página (segmento 8), el diccionario de patrones (12), la región halftone
lossless (13) y `End of Page`. El stream JBIG2 de 154 bytes tiene SHA-256
`8bd9d7f5d94b0fbfa9b741d57123cda73b5d7441e1b5b0f89b6d4ebd729e579e`.
El generador
`oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_halftone_subset_oracle.py`
reproduce un PDF mínimo sin `End of Page` en el stream de imagen y sin
`JBIG2Globals` (SHA-256 del PDF
`9503419f32b4e067ec2d0cff104e0ed494b29139af9aad18f37aa699191c13a9`);
`qpdf --check` no detecta errores. Poppler 24.02.0, mediante `pdfimages`,
extrae un PBM P4 de 64×56: 448 bytes de raster, 568 bits negros y SHA-256
`42444cb15d891b0574fffe070f08ae0ddf281a9c1d3c2ff5a764871f5fb06019`.
El contrato público `annex_h_halftone_region_matches_poppler_pixels_and_output_limit`
comprueba esa salida nativa exacta, la inversión de polaridad de la ruta PDF,
y la frontera de salida 447 rechazado/448 aceptado. Pasaron los 45 contratos
públicos JBIG2, `cargo fmt --all --check` y `git diff --check`. La extracción con
`pdfimages` sirve como oráculo de los píxeles codificados; el raster renderizado
por `pdftoppm` depende del escalado. El fixture Annex H ya estaba en el
worktree; no se añade el PDF derivado al repositorio. La procedencia/licencia
del fixture y las demás variantes de diccionario y halftone aún requieren
verificación para cerrar estas filas.

El generador acepta ahora las variantes `type22`, `and`, `xor`, `xnor`,
`replace`, `default1` y `default1_and`. Cada una cambia solo el tipo de
segmento o el byte de flags de semitonos; `pdfimages` de Poppler 24.02.0
devuelve 568, 0, 568, 584, 568 y 1152 bits negros respectivamente para las
primeras seis. El decoder acotado coincide byte a byte en todos esos casos,
incluida la composición del tipo inmediato 22; el contrato público
`annex_h_halftone_composition_variants_match_poppler_pixels` conserva los
SHA-256 de sus raster. Dos desplazamientos de grid, cuatro píxeles a la
izquierda o arriba sin `HENABLESKIP`, también coinciden byte a byte con
Poppler (532 y 540 bits negros, respectivamente). `default1_and` produce una
discrepancia: Poppler da 840 bits negros y SHA-256
`0ca1c31cc1e4f274ef0d7aaf6419588156c61a330c8bee318e783d7c1c5a2337`,
mientras la ruta acotada da 568 y el raster de OR/inicial 0. La región mide
32×36 y la cuadrícula 8×9 sitúa patrones de 4×4 desde origen cero con paso
horizontal de cuatro píxeles y vertical de cuatro; cubre la región una vez
sin solapamientos. Según T.88 §6.6.5, AND desde 1 y OR desde 0 producen en
este caso los mismos píxeles. El contrato verifica esa igualdad normativa,
pero no usa el raster discrepante de Poppler como expectativa. En el
[código de Poppler 24.02.0](https://skia.googlesource.com/third_party/poppler/+/refs/tags/poppler-24.02.0/poppler/JBIG2Stream.cc),
`JBIG2Bitmap::combine` calcula `m1 = 0xff >> (x1 & 7)` y, en su ruta de un
solo byte para AND, combina `dest &= (...) | m1`; cuando un mosaico de 4
píxeles acaba exactamente en el límite de byte (`x1 & 7 == 0`), `m1` es
`0xff` y la operación no cambia el destino. Esto explica los bits negros
adicionales de Poppler en `default1_and`. `jbig2dec` 0.20 obtiene solo 35 bits
negros para ese caso; su causa no se investigó todavía. Ninguna de esas dos
salidas se usa como oráculo frente a la igualdad de mosaicos sin solapamiento.

`HENABLESKIP` revela otra limitación del mismo oráculo. Activar skip sin
cambiar el grid debería producir una máscara vacía porque el mosaico cubre
32×36 exactamente; el contrato
`annex_h_halftone_empty_skip_mask_preserves_pixels` comprueba que la ruta
acotada conserva los 568 bits negros. Poppler extrae 441. En
`readHalftoneRegionSeg` de la fuente citada, Poppler compara
`((xx + patW) >> 8) <= 0` y su equivalente vertical: `xx`/`yy` están en
unidades de 1/256, pero `patW`/`patH` están en píxeles. En el origen cero
marca indebidamente la primera columna y fila como omitidas. `jbig2dec` 0.20
coincide byte a byte con la ruta acotada para el skip vacío y para tres grids
desplazados con skip: izquierda 435 bits
(`ecd3fbe316e46397e14d815f0362c1a49cbd894d06e7020870507e62c338a31f`),
arriba 414 bits
(`53dcaffa8e41df6a61308fe7cfc25c18277d616739ccdbf12388eec4f33b867b`)
y ambos 441 bits
(`a54d0917edd285810e279b7b3477375c019ccf941940542854dc946fb3eea5f1`).
El contrato `annex_h_halftone_shifted_skip_matches_jbig2dec_pixels` congela
esos raster. Poppler difiere en los tres, así que sus salidas no se usan como
oráculo de conformidad para `HENABLESKIP`. Pasaron los 49 contratos públicos
JBIG2, formato y `git diff --check` tras esta ampliación.

JBG-08: el selector de plantilla del diccionario Annex H (`0x06`, plantilla
3) se cambió aisladamente a 0, 1 y 2 sin alterar los datos comprimidos ni la
región halftone. `pdfimages` de Poppler 24.02.0 y `jbig2dec` 0.20 `-e`
coinciden byte a byte para las cuatro plantillas. Sus raster P4 de 64×56
tienen respectivamente 543, 597, 597 y 568 bits negros; los SHA-256 son
`04f28f423e0c3f56224c6bcfc3fbeea7feda3a3455d58018c2d7d69ff3913292`,
`bb58522f33964bee1cd90b3007cee7959eda4eef00d19216cfb1a59dd1920ac2`,
`9e78cd64cf5b27014e872d70004addb27c56b0bd08dcaa2911ab31a68e13d973` y
`42444cb15d891b0574fffe070f08ae0ddf281a9c1d3c2ff5a764871f5fb06019`.
El generador permite reproducir `pattern_template0` a `pattern_template3` y
el contrato `annex_h_pattern_dictionary_templates_match_two_decoders`
verifica las salidas. Esta evidencia cubre el selector de plantillas
aritméticas sobre un solo diccionario 4×4; no acredita todas las formas de
diccionario ni la ruta MMR. Pasaron 50 contratos públicos JBIG2.

JBG-08/MMR: `generate_jbig2_mmr_patterns.c` define 16 patrones distintos de
4×4 mediante el bit `(indice >> ((x + y) % 4)) & 1` y codifica su bitmap
colectivo de 64×4 como una strip Group 4 con libtiff 4.5.1. El código fuente
del generador es original del proyecto (MIT); `pattern-mmr-4x4x16.mmr` es su
salida de 70 bytes (SHA-256
`0940561c52e8117de23a5247d36ed69041537ad5df739d75ff38bbec321956e5`).
El bitmap colectivo crudo de 32 bytes tiene SHA-256
`3b0a1296ec987e22e19763c645a0254bf348f6135df8a77009038b940c744278`.
El test de biblioteca
`libtiff_mmr_collective_bitmap_splits_into_sixteen_patterns` verifica cada
uno de los 256 píxeles de los patrones frente a esa fórmula.

La variante `pattern_mmr` del generador de PDF sustituye solo el segmento
de diccionario y su longitud; conserva la región halftone Annex H. El JBIG2
embebido tiene SHA-256
`3f8f25f1fc9eb14a3831a4f7bef14adb274cc0bd3bc4dd9d4a876b1caf42b42f`;
el PDF, `9bfb4c8497a3d9f6a1cfb5cc4dcf0aa664b9a56be4c765e3c946ba844ee9f4bb`.
`qpdf --check` pasa. Poppler 24.02.0 `pdfimages` y `jbig2dec` 0.20 `-e`
extraen el mismo raster P4 de 64×56 con 576 bits negros y SHA-256
`6bce11b20563bb90da35f12660a8768705f1689f049455c51060f90492d32f9a`.
El contrato `libtiff_mmr_pattern_dictionary_matches_two_decoders` coincide
byte a byte con ambos. La salida MMR regenerada desde el generador C iguala
el SHA-256 del fixture; `provenance.json` registra origen, licencia MIT,
geometría, configuración y expectativa. Pasaron 51 contratos públicos
JBIG2; esta prueba cubre una geometría y 16 patrones, por lo que JBG-08
sigue parcial.

Reproducción desde la raíz del repositorio (los archivos generados quedan en
`/tmp`):

```sh
cc -Wall -Wextra -Werror oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_patterns.c -ltiff -o /tmp/issue882-pattern-encode
/tmp/issue882-pattern-encode /tmp/issue882-pattern
sha256sum /tmp/issue882-pattern.mmr oxidize-pdf-core/tests/fixtures/issue882/pattern-mmr-4x4x16.mmr
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_halftone_subset_oracle.py /tmp/issue882-pattern-mmr.pdf pattern_mmr
qpdf --check /tmp/issue882-pattern-mmr.pdf
pdfimages /tmp/issue882-pattern-mmr.pdf /tmp/issue882-pattern-mmr-poppler
jbig2dec -e -o /tmp/issue882-pattern-mmr-jbig2dec.pbm /tmp/issue882-pattern-mmr.jb2
```

JBG-07/vectores de grid: cuatro variantes de Annex H cambian solamente
`HRX`, `HRY`, `HGX` y `HGY` en unidades de 1/256. El generador reproduce
`rotated_small` (`1024,128,0,0`), `rotated_large` (`768,256,0,0`),
`fractional_origin` (`1024,0,128,-128`) y `rotated_fractional`
(`896,192,-256,384`), en ese orden. Poppler 24.02.0 y `jbig2dec` 0.20
coinciden byte a byte en los tres primeros raster P4 de 64×56: 493, 476 y
565 bits negros, con SHA-256
`c4cd87963e3c26ce418821693336f34e46a32040efd1f7d7a48510c14d8e4d35`,
`b77318f119ee0fa9b0503d63ac77a3c846b57205f76aa50176507fcf4ee66de5` y
`1a51d2ae6871022dfe9064199ce5ba6fcbd25f283a12f43b645c86bb52f25e18`.
La ruta acotada coincide con ambos. En `rotated_fractional`, la ruta acotada
y `jbig2dec` coinciden en 518 bits negros y SHA-256
`98240d55db40c4b1fe1ef187514203a578e4944cb5d2468bac011f079ed253cb`;
Poppler también da 518 bits, pero SHA-256
`41d72cc304650810b2684d594458b91b959ea65e44fe84434f71392d3e692ae1`.
El contrato `annex_h_halftone_grid_vectors_match_independent_oracles`
conserva los cuatro casos y señala el oráculo único del último. La diferencia
son únicamente los píxeles de página `(17,21)` y `(18,21)`, con el bit negro
desplazado entre ellos. Corresponden a un patrón cuyo origen local es
`(-1,5)`. En la rama `x < 0` de un solo byte de
[`JBIG2Bitmap::combine` de Poppler 24.02.0](https://skia.googlesource.com/third_party/poppler/+/refs/tags/poppler-24.02.0/poppler/JBIG2Stream.cc),
la operación OR usa `dest |= src1 & m2` y el puntero fuente solo descarta
bytes completos con `(-x >> 3)`: no desplaza los bits al recortar un origen
negativo de un píxel. Dos regresiones de `Bitmap::combine` verifican el
recorte asimétrico en `x=-1` y el AND de dos patrones de cuatro píxeles a
ambos lados de un límite de byte; ambas pasan. Esta evidencia explica la
divergencia de Poppler, pero el corpus de grid de JBG-07 sigue incompleto.

JBG-07/tipo 20: `generate_jbig2_auxiliary_oracle.py --halftone` genera un
stream PDF sin `End of Page` con cuatro segmentos: información de página 0
(1×1, blanca, buffer auxiliar permitido), diccionario MMR 1 (los 16 patrones
4×4 del proyecto), región halftone intermedia 2 y refinamiento inmediato 3 que
refiere a 2. El stream tiene SHA-256
`0e990ca766e8e50ef4ecb0a18995fc03b7c70c4c10640241872c924d5b1707c8`;
el PDF generado,
`7000c652d78a9f97c75fec040428e360968e2d194747c5ae8592e1916c483d7f`.
`qpdf --check` pasa y `pdfimages` de Poppler 24.02.0 extrae `P4`, 1×1,
raster `0x80`. El contrato
`intermediate_halftone_is_consumed_by_immediate_refinement` verifica el
mismo píxel nativo y los samples PDF `0x7f`, acepta límite de salida 1,
rechaza 0 y rechaza una referencia ausente. Poppler devuelve un píxel blanco
si se elimina el refinamiento, coherente con que el tipo 20 no se componga
directamente en la página. La ruta bounded rechaza ese stream aislado al
cerrar porque deja sin consumir el buffer auxiliar permitido por el flag de
página. [T.88 §8.2, paso 6](https://www.itu.int/rec/T-REC-T.88-201808-I/en)
exige que no queden buffers auxiliares al terminar la página; el contrato
comprueba el rechazo tipado de ese caso. El resultado blanco de Poppler para
el stream aislado es una aceptación permisiva, no un oráculo de conformidad.
`jbig2dec` 0.20 advierte `failed to find reference bitmap` para el segmento
de refinamiento y no se usa como oráculo de este caso. La entrada
`intermediate-halftone-type20` de `provenance.json` registra origen, licencia
MIT, configuración, dimensiones y hashes. JBG-07 sigue parcial por las
otras variantes y oráculos pendientes.

JBG-07/MMR de planos: `generate_jbig2_mmr_halftone_plane.c` codifica la fila
blanco/negro de 2×1 (`0x40`) con libtiff Group 4. El strip crudo tiene
SHA-256
`0fee6f66757dbdf606952e5f2a9a491f4a2c9decaae6ca78cda749250ca3444d`.
`generate_jbig2_mmr_halftone_oracle.py` usa ese strip como diccionario de dos
patrones 1×1 y como plano MMR único de una cuadrícula 2×1; el stream JBIG2
con `End of Page` tiene SHA-256
`c00e131989a3b524c487ef8456577743fe739e337746bff08ee0f8a3d04577f0`
y el PDF generado,
`f099b0196895bf1f42dc1a6207d0353016ca99e8bc814a77a462b03e17e81c5a`.
`qpdf --check` pasa. Poppler 24.02.0 `pdfimages` y `jbig2dec` 0.20 `-e`
producen el mismo PBM P4 2×1 con raster `0x40` (SHA-256
`78298324a85d3e6a76ff30de4928c7938ed0eb0e030ab44f1531470abd7beab3`).
`libtiff_mmr_halftone_plane_matches_two_decoders` verifica ese byte nativo,
los samples PDF `0xbf`, el límite de salida 0/1 y los hashes de entrada. Los
54 contratos públicos JBIG2 pasan, junto con formato, Clippy con
`-D warnings` y `git diff --check`. El generador Annex H existente conserva
los hashes PDF y JBIG2 base tras aceptar dimensiones opcionales. El caso no
prueba planos múltiples ni la combinación XOR de planos.

```sh
cc -Wall -Wextra -Werror oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_plane.c -ltiff -o /tmp/issue882-mmr-plane
/tmp/issue882-mmr-plane oxidize-pdf-core/tests/fixtures/issue882/mmr-halftone-plane-2x1.mmr
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_oracle.py /tmp/issue882-mmr-halftone.pdf
qpdf --check /tmp/issue882-mmr-halftone.pdf
pdfimages /tmp/issue882-mmr-halftone.pdf /tmp/issue882-mmr-halftone-poppler
jbig2dec -e -o /tmp/issue882-mmr-halftone-jbig2dec.pbm /tmp/issue882-mmr-halftone.jb2
```

JBG-07/dos planos MMR: el mismo generador produce un bitmap colectivo 4×1
`0x10` (cuatro patrones 1×1: blanco, blanco, blanco, negro) y un plano 2×1
`0x00`. La fila `0x40` anterior es el plano alto. Según la reconstrucción
Gray del halftone, el plano bajo codificado `00` se combina por XOR con el
alto `01`: los índices finales son 0 y 3. Los strips de patrones y plano
alto comparten SHA-256
`0fee6f66757dbdf606952e5f2a9a491f4a2c9decaae6ca78cda749250ca3444d`;
el plano bajo tiene SHA-256
`5a82dec7e06435059e67e674c31367da635cfa6819f7060a71492fede8cfa44f`.
El JBIG2 generado tiene SHA-256
`c09246e47b558ade33d47d4e436ca1fca56153310a431ac06841bdaf3b72580c`
y el PDF,
`28a82f73a204cf99625c9bbf54d975e288ecc774fa45c64856c5e39b0b32d2b5`.
`qpdf --check` pasa; Poppler 24.02.0 y `jbig2dec` 0.20 extraen el mismo
PBM P4 2×1 con raster `0x40`, como la ruta bounded. El contrato público
`libtiff_mmr_halftone_two_planes_reconstruct_gray_indices` comprueba también
los samples PDF `0xbf`; pasan los 55 contratos JBIG2. Quedan pendientes tres
o más planos, índices diferentes y otras geometrías. Pasan formato, Clippy
con `-D warnings` y `git diff --check`.

```sh
/tmp/issue882-mmr-plane oxidize-pdf-core/tests/fixtures/issue882/mmr-halftone-zero-2x1.mmr 2 00
/tmp/issue882-mmr-plane oxidize-pdf-core/tests/fixtures/issue882/mmr-halftone-patterns-4x1.mmr 4 10
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_oracle.py /tmp/issue882-mmr-two-planes.pdf two_planes
qpdf --check /tmp/issue882-mmr-two-planes.pdf
pdfimages /tmp/issue882-mmr-two-planes.pdf /tmp/issue882-mmr-two-planes-poppler
jbig2dec -e -o /tmp/issue882-mmr-two-planes-jbig2dec.pbm /tmp/issue882-mmr-two-planes.jb2
```

JBG-07/API-09: T.88 §6.6.5 fija `HBPP = ceil(log2(HNUMPATS))` y Annex C.5
decodifica esa cantidad de planos. La ruta acotada dejaba sin comprobar si el
cuerpo de la región terminaba al consumir el último plano MMR; con un patrón
no consume ningún plano y aceptaba igualmente un byte residual. Las pruebas
`zero_plane_halftone_rejects_unused_payload` y
`mmr_halftone_rejects_data_after_last_plane` fallaron en RED y pasan al exigir
consumo completo para MMR y para cero planos. El contrato público
`libtiff_mmr_halftone_plane_matches_two_decoders` añade un byte tras el EOFB
del fixture válido, aumenta la longitud declarada del segmento y exige
`InvalidData` en vez de una página parcial. Pasaron las 13 pruebas focales,
55 contratos públicos JBIG2 y 6966/6969 pruebas de biblioteca (3 ignoradas).
También pasan formato, Clippy con `-D warnings` y `git diff --check`.
La suite completa del paquete terminó con código 0, incluidos integración y
documentación, después de esta corrección.
Quedan pendientes otras variantes de terminación y el resto de JBG-07.

JBG-07/tres planos MMR: `generate_jbig2_mmr_halftone_plane.c` codifica el
bitmap colectivo 8×1 `0x04`, que define ocho patrones 1×1 con solo el índice
5 negro. El strip de patrones tiene SHA-256
`ddd06d90e9a69771e0d304777353897d8f50083b8d5d08c6c6d0cf566db1a57c`.
Cada uno de los tres planos MMR codifica `01` en la cuadrícula 2×1; la
reconstrucción Gray mediante XOR produce índice 5 en la segunda celda. El
stream JBIG2 generado tiene SHA-256
`421929d5c4db67d270c246d66ed0349b78433db209aa262fc9abc092bca3fbac`;
el PDF,
`48120eec0fa6f5002751222a138c8237ae136276d6fdd4c48ce05cb17d39423e`.
`qpdf --check` pasa, y Poppler 24.02.0 y `jbig2dec` 0.20 extraen el mismo
PBM P4 2×1, raster `0x40`. El contrato público
`libtiff_mmr_halftone_three_planes_reconstruct_index_five` obtiene el mismo
byte por `decode_embedded`; pasan 56 contratos públicos JBIG2. Este vector
no cubre otras geometrías ni índices distintos de 5. Pasan formato, Clippy
con `-D warnings` y `git diff --check`; los fixtures de uno y dos planos se
regeneran con sus hashes intactos.

```sh
/tmp/issue882-mmr-plane oxidize-pdf-core/tests/fixtures/issue882/mmr-halftone-patterns-8x1.mmr 8 04
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_oracle.py /tmp/issue882-mmr-three-planes.pdf three_planes
qpdf --check /tmp/issue882-mmr-three-planes.pdf
pdfimages /tmp/issue882-mmr-three-planes.pdf /tmp/issue882-mmr-three-planes-poppler
jbig2dec -e -o /tmp/issue882-mmr-three-planes-jbig2dec.pbm /tmp/issue882-mmr-three-planes.jb2
```

JBG-07/grid MMR 2×2: el generador libtiff ahora codifica dos filas de un
byte, `0x40` (`01`) y `0x80` (`10`), en un solo strip Group 4. El strip tiene
SHA-256
`bd28b4b5e961b3b2e0e8948a9569f040b44beb8eae406cd952277fe543f06dc5`.
El diccionario contiene dos patrones 1×1 (blanco y negro); el stream JBIG2
tiene SHA-256
`93491fea075bfe5c38c5a200b80f2e2c460e1f80aa1c7fc25d36a0481eeabd65`
y el PDF,
`c41508aacff3c0b8fa48aca6d55996b19de5fd5fb20645eb8b5d4f1d7dd09735`.
`qpdf --check` pasa. Poppler 24.02.0 y `jbig2dec` 0.20 extraen idéntico
PBM P4 2×2, raster `0x40,0x80` (SHA-256
`14f134355f705bd1f7b7b8dee870ee5872f40b38a51eab820194a0c9b1bbcbdc`).
`libtiff_mmr_halftone_two_row_grid_matches_two_decoders` verifica los bytes
nativos y los samples PDF `0xbf,0x7f`; pasan 57 contratos públicos JBIG2,
formato, Clippy con `-D warnings` y `git diff --check`. Los fixtures previos
se regeneran byte a byte.
El caso cubre el cambio de fila dentro de un plano MMR, sin abarcar grids de
mayor tamaño.

```sh
/tmp/issue882-mmr-plane oxidize-pdf-core/tests/fixtures/issue882/mmr-halftone-grid-2x2.mmr 2 40 80
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_oracle.py /tmp/issue882-mmr-grid-2x2.pdf grid_2x2
qpdf --check /tmp/issue882-mmr-grid-2x2.pdf
pdfimages /tmp/issue882-mmr-grid-2x2.pdf /tmp/issue882-mmr-grid-2x2-poppler
jbig2dec -e -o /tmp/issue882-mmr-grid-2x2-jbig2dec.pbm /tmp/issue882-mmr-grid-2x2.jb2
```

JBG-07/grid MMR 3×2: el generador libtiff codifica en un solo strip Group 4
las filas `101` (`0xa0`) y `010` (`0x40`), con SHA-256
`5093282a152ab36ed4b975cc047c33c9026ca9969fa9dfe6f9ef39df389da07e`.
El stream JBIG2 tiene SHA-256
`1f27b0428bca9ba5eee805b0f905b9208fa216b65f34deba9408c043b7f834bf`
y el PDF generado,
`8f777a6b315666ccd4103169f49bec30615baf983d27573167e9c4d448cb55c3`.
`qpdf --check` pasa; Poppler 24.02.0 y `jbig2dec` 0.20 extraen el mismo
bitmap P4 3×2, raster `0xa0,0x40`. Poppler produce samples PDF
`0x5f,0xbf`. El contrato público compara bytes nativos y samples y fija
el límite Output 1/2. Los cinco modos previos del generador se regeneran
con sus hashes JBIG2 intactos. Este caso amplía el ancho del grid y verifica
dos filas diferentes, sin cubrir más geometrías, skip ni otros patrones.
Pasan 62 contratos públicos JBIG2, formato, Clippy con `-D warnings` y
`git diff --check`.

```sh
/tmp/issue882-mmr-plane oxidize-pdf-core/tests/fixtures/issue882/mmr-halftone-grid-3x2.mmr 3 a0 40
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_oracle.py /tmp/issue882-mmr-grid-3x2.pdf grid_3x2
qpdf --check /tmp/issue882-mmr-grid-3x2.pdf
pdfimages -png /tmp/issue882-mmr-grid-3x2.pdf /tmp/issue882-mmr-grid-3x2-poppler
jbig2dec -e -o /tmp/issue882-mmr-grid-3x2-jbig2dec.pbm /tmp/issue882-mmr-grid-3x2.jb2
```

JBG-07/grid MMR desplazado: la variante `shifted_grid_3x2` conserva las
filas de índices `101/010`, pero sitúa su grid 3×2 en el origen fijo
`(256,256)` de una página 4×3. El stream JBIG2 (SHA-256
`d86f90141f94703a672086553aa957b8577b930758b424df240f11747c873473`)
produce bitmap nativo `00,50,20`; el PDF (SHA-256
`5cb13c8a06ed3137ac28cc3fe5bac266265c00c4fb1954822efbcb74750e680f`)
produce samples `ff,af,df`. `qpdf --check` pasa y los oráculos Poppler
24.02.0 y `jbig2dec` 0.20 coinciden byte a byte con esas salidas. El
contrato público comprueba ambas y Output 2/3. El PDF y stream originales
de grid 3×2 conservan sus hashes. JBG-07 sigue parcial por otras
posiciones, vectores, skip y combinaciones de planos.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_oracle.py /tmp/issue882-mmr-shifted-grid.pdf shifted_grid_3x2
qpdf --check /tmp/issue882-mmr-shifted-grid.pdf
pdfimages -png /tmp/issue882-mmr-shifted-grid.pdf /tmp/issue882-mmr-shifted-grid-poppler
jbig2dec -e -o /tmp/issue882-mmr-shifted-grid-jbig2dec.pbm /tmp/issue882-mmr-shifted-grid.jb2
```

JBG-07/grid MMR rotado: la variante `rotated_grid_3x2` usa las filas de
índices `101/010`, origen fijo `(512,512)` y vectores `(0,256)/(256,0)`
sobre una página 4×3. El stream JBIG2 tiene SHA-256
`e8a2565e1ea28fb980967cf30f7ce02222134f65e5861edead66ba574c070026`;
el PDF, `30896fbefa56c10b657844a53d34306c2cc6eb30a4a3816478aa5e09421d7ee5`.
`qpdf --check` pasa. Poppler 24.02.0 extrae samples PDF `df,ef,df`
(PNG SHA-256 `d0e809ba5b5335f3e60f75cd6c4c3dd2a2f184561003815407114985995d9a5d`)
y `jbig2dec` 0.20 emite PBM P4 con raster nativo `20,10,20`
(SHA-256 `92449e07a37b8b6b15c29024ea05fc2efd175d480200d54d219ee372423ee604`).
El contrato público verifica ambos y Output 2/3. JBG-07 sigue parcial
para skip, vectores fraccionarios y otras combinaciones de planos.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_oracle.py /tmp/issue882-mmr-rotated-grid.pdf rotated_grid_3x2
qpdf --check /tmp/issue882-mmr-rotated-grid.pdf
pdfimages -png /tmp/issue882-mmr-rotated-grid.pdf /tmp/issue882-mmr-rotated-grid-poppler
jbig2dec -e -o /tmp/issue882-mmr-rotated-grid-jbig2dec.pbm /tmp/issue882-mmr-rotated-grid.jb2
```

JBG-07/grid MMR fraccionario: `fractional_grid_3x2` usa origen fijo
`(256,256)` y vectores `(384,128)` sobre una página 5×4. El stream JBIG2
tiene SHA-256 `8e5afe558e6f86e1a7184429e3797110d08dd07c5326cbfaf355a022f626d50c`;
el PDF, `d03c1dc9cd2d6d7f31f3503548ef32b422e1170b1bc86b8c4d4c809e6d8478ab`.
`qpdf --check` pasa. Poppler 24.02.0 extrae samples PDF `f7,bf,ef,ff`
(PNG SHA-256 `6ee010f07090d2f13d58626514fa9bb25d67412e41ca49141b257d983d326370`)
y `jbig2dec` 0.20 emite PBM P4 nativo `08,40,10,00`
(SHA-256 `14b942e9ec0318c4e720410d92afffca6e17ebafa35fe8d07f2dd5a60268664b`).
El contrato público verifica ambos y Output 3/4. JBG-07 sigue parcial
para skip y otras combinaciones de planos y vectores.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_oracle.py /tmp/issue882-mmr-fractional-grid.pdf fractional_grid_3x2
qpdf --check /tmp/issue882-mmr-fractional-grid.pdf
pdfimages -png /tmp/issue882-mmr-fractional-grid.pdf /tmp/issue882-mmr-fractional-grid-poppler
jbig2dec -e -o /tmp/issue882-mmr-fractional-grid-jbig2dec.pbm /tmp/issue882-mmr-fractional-grid.jb2
```

JBG-07/dos planos MMR en grid 3×2: el plano alto reutiliza las filas `101`
y `010`; libtiff codifica el plano bajo `001` y `000` en un segundo strip
(SHA-256 `e3bfb065e1456d37a5c1c92953c4dee25bafc4f7155d31c65585c3bb82622e24`).
Con cuatro patrones 1×1 (solo índice 3 negro), la reconstrucción Gray/XOR
produce índices `[3,0,2]` y `[0,3,0]`. El stream JBIG2 tiene SHA-256
`091c6b60437abbecb632d0947a787c5374f99bfdd2c343294526afef8f754e98`
y el PDF,
`f5c6367edf3b54b035ac77ac662c9abc914fdba50edbfa0c2800dc21dad76754`.
`qpdf --check` pasa; Poppler 24.02.0 y `jbig2dec` 0.20 extraen P4 3×2
`0x80,0x40`; Poppler produce samples PDF `0x7f,0xbf`. El contrato público
comprueba ambos resultados. Las demás variantes de grid, skip y planos
mantienen JBG-07 parcial. Pasan 63 contratos públicos JBIG2, formato,
Clippy con `-D warnings` y `git diff --check`.

```sh
/tmp/issue882-mmr-plane oxidize-pdf-core/tests/fixtures/issue882/mmr-halftone-grid-3x2-low.mmr 3 20 00
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_mmr_halftone_oracle.py /tmp/issue882-mmr-two-planes-grid-3x2.pdf two_planes_grid_3x2
qpdf --check /tmp/issue882-mmr-two-planes-grid-3x2.pdf
pdfimages -png /tmp/issue882-mmr-two-planes-grid-3x2.pdf /tmp/issue882-mmr-two-planes-grid-3x2-poppler
jbig2dec -e -o /tmp/issue882-mmr-two-planes-grid-3x2-jbig2dec.pbm /tmp/issue882-mmr-two-planes-grid-3x2.jb2
```

JBG-01/JBG-11/JBG-14/dos páginas: `generate_jbig2_two_page_oracle.py` crea
archivos autónomos con los mismos segmentos y cuerpos en organizaciones
secuencial (SHA-256
`c8f9e1a900e51f0f9c51faa1c868d540d6cde7a7c5204415458f198651976fbd`)
y de acceso aleatorio (SHA-256
`848126dc4982a7340daf0cd87b8ee8140631950da64b3b050e53060143ff8d87`).
La página 1 usa un strip genérico MMR 2×1 con raster `0x40`; la página 2
usa uno 3×2 con raster `0xa0,0x40`. `jbig2dec` 0.20 emite en ambos casos
los mismos dos PBM P4 concatenados (SHA-256
`4e9b421a782d7564df01e1f29635435771817b87b713b9466e859183fe19fcb3`).
El contrato público `two_page_files_match_independent_decoder_in_both_organizations`
verifica número, orden, dimensiones y bytes de ambas páginas. También fija
Output 2/3, Pages 1/2 y Segments 6/7 como fronteras de error/éxito para
el documento completo. No prueba otras combinaciones de referencias,
retención o páginas striped; las tres filas de matriz permanecen parciales.
Pasan 64 contratos públicos JBIG2, formato, Clippy con `-D warnings` y
`git diff --check`.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_two_page_oracle.py /tmp/issue882-two-page
jbig2dec -o /tmp/issue882-two-page-sequential.pbm /tmp/issue882-two-page-sequential.jb2
jbig2dec -o /tmp/issue882-two-page-random.pbm /tmp/issue882-two-page-random.jb2
```

JBG-01/JBG-02/JBG-11/JBG-14/diccionario global compartido: el mismo
generador, con `shared_pattern`, crea un diccionario de dos patrones MMR
asociado a página 0 y retenido. Las regiones halftone de páginas 1 y 2
refieren al segmento 0. El archivo secuencial tiene SHA-256
`af59eb36e5d0f13443339140fa09357b88f58033713c80d856c614bad625ee3c`
y el de acceso aleatorio,
`e9d00131076de8d114e2212e7588a8cccf6d71f2c3b62811e8659a21ce0e3412`.
`jbig2dec` 0.20 produce en ambos el mismo PBM de dos páginas que en el
caso genérico previo: SHA-256
`4e9b421a782d7564df01e1f29635435771817b87b713b9466e859183fe19fcb3`.
El contrato público fija References 1/2 como frontera de error/éxito.
Quitar el bit de retención del segmento global en el primer uso hace que
la segunda página falle con referencia ausente, en ambas organizaciones.
Esto no agota las relaciones entre globals de PDF ni los demás tipos de
diccionario; las filas siguen parciales. Pasan 65 contratos públicos JBIG2,
formato, Clippy con `-D warnings` y `git diff --check`.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_two_page_oracle.py /tmp/issue882-two-page-shared shared_pattern
jbig2dec -o /tmp/issue882-two-page-shared-sequential.pbm /tmp/issue882-two-page-shared-sequential.jb2
jbig2dec -o /tmp/issue882-two-page-shared-random.pbm /tmp/issue882-two-page-shared-random.jb2
```

JBG-13/PDF con globals compartidos: `generate_jbig2_pdf_shared_globals_oracle.py`
crea dos páginas, cada una con un XObject `/JBIG2Decode` cuyo `DecodeParms`
apunta al mismo objeto indirecto `/JBIG2Globals 9 0 R`. El PDF tiene SHA-256
`18301cfc8c2641f8beae55bfcdc930960f64991724536b51805f67fbba7010c4`.
`qpdf --check` pasa y Poppler 24.02.0 `pdfimages -png` extrae los samples
`bf` (2×1) y `5f,bf` (3×2). El contrato público
`two_pdf_images_reuse_one_jbig2_globals_stream` pasa el mismo stream global
resuelto a ambos filtros y además abre el PDF con `PdfDocument`, resuelve los
dos XObjects y decodifica sus `DecodeParms` con la referencia indirecta al
objeto 9; prueba Output 1/0 y 2/1 en ambas rutas. La fila JBG-13
permanece parcial para otras interacciones y corpus PDF. Pasan 66 contratos
públicos JBIG2.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_pdf_shared_globals_oracle.py /tmp/issue882-two-page-shared.pdf
qpdf --check /tmp/issue882-two-page-shared.pdf
pdfimages -png /tmp/issue882-two-page-shared.pdf /tmp/issue882-two-page-shared-poppler
```

JBG-13/API-05-06/`JBIG2Globals` filtrados: una variante del PDF anterior
comprime el stream global 9 con Flate y un predictor PNG; sus `DecodeParms`
están en el objeto indirecto 10. Antes de corregir
`PdfDocument::resolve_jbig2_globals`, el test público fallaba con
`DecodeParms must be a dictionary, an array, or null`: se había resuelto
la referencia al stream global, pero no sus parámetros internos. El parser
resuelve ahora esos parámetros con la misma validación de referencias
usada por los streams normales. El PDF nuevo tiene SHA-256
`b6aad04ce437a773373611638f50ad452a8ea421725e2862ec68b9a83fca34d0`;
el generador sin la opción nueva conserva el hash anterior. `qpdf --check`
pasa y Poppler 24.02.0 extrae `bf` para 2×1 y `5f,bf` para 3×2. El test
Rust abre el PDF, decodifica ambas imágenes y comprueba que el intermedio
Flate de 23 bytes cabe con límite 23, mientras que 22 falla como Output.
La fila sigue parcial por más variantes de filtros y relaciones de globals.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_pdf_shared_globals_oracle.py /tmp/issue882-two-page-shared-predictor.pdf --predictor-globals
qpdf --check /tmp/issue882-two-page-shared-predictor.pdf
pdfimages -png /tmp/issue882-two-page-shared-predictor.pdf /tmp/issue882-two-page-shared-predictor-poppler
```

API-05/`DecodeParms` nulo indirecto: [PDF Reference 1.7 §3.3.7](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf)
permite `null` como entrada sin parámetros y los objetos PDF pueden ser
indirectos. Una prueba del documento falló en RED: `DecodeParms 6 0 R`
resolvía a `null`, pero el helper lo rechazaba por haber seguido una
referencia. Se eliminó esa distinción; ahora se acepta tanto como valor
único de `DecodeParms` como dentro del array de una cadena
`ASCIIHexDecode→RunLengthDecode`. Ambos filtros producen `0x98` con
sus límites intermedios. Esto no cambia el rechazo de referencias
circulares, tipos incorrectos o arrays de longitud inválida. API-05 sigue
parcial hasta agotar la matriz de referencias y filtros.

JBG-13/API-05-06/`Filter` indirecto: la variante
`two-page-shared-pdf-indirect-filter.pdf` guarda el nombre `/FlateDecode`
en el objeto 11 y lo refiere desde el stream global 9; los parámetros PNG
siguen en el objeto 10. [PDF Reference 1.7, tabla 3.4](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf)
define `Filter` como nombre o array, y la sintaxis PDF permite referir
objetos indirectos. El PDF tiene SHA-256
`f8fe775805cf907d30843991cebccf6f7742c12390cdcd12088de76cae8824aa`;
`qpdf --check` pasa y Poppler 24.02.0 extrae las mismas filas `bf` y
`5f,bf`. El test público fallaba en RED con `invalid JBIG2Globals Filter
type`; ahora `PdfDocument` resuelve `Filter` tanto en streams normales como
en `JBIG2Globals`. Una prueba adicional resuelve nombre y array indirectos,
incluida una entrada indirecta dentro del array, y rechaza tipos incorrectos
y una referencia circular. El PDF con nombre de filtro directo conserva su
hash anterior. JBG-13 y API-05 permanecen parciales para otras variantes.

```sh
python3 oxidize-pdf-core/tests/fixtures/issue882/generate_jbig2_pdf_shared_globals_oracle.py /tmp/issue882-global-filter-indirect.pdf --predictor-globals --indirect-global-filter
qpdf --check /tmp/issue882-global-filter-indirect.pdf
pdfimages -png /tmp/issue882-global-filter-indirect.pdf /tmp/issue882-global-filter-indirect-poppler
```

API-06/JBG-13, presupuesto de cadenas de filtros: tanto
`decode_stream_with_limit` como `decode_jbig2_globals` construían una lista
de nombres de filtros sin reservar su almacenamiento en el presupuesto y
recorrían las etapas sin cobrar el despacho. Una prueba RED/GREEN con un
`ASCIIHexDecode` global vacío fija el límite de Allocation en
`256 + size_of::<&str>()` bytes y el de Work en 4 unidades; uno menos en
cualquiera de los dos límites falla con el recurso correspondiente. Las
pruebas de cadenas Hex, RunLength, LZW y Flate se ajustaron para contabilizar
la lista; las 12 pruebas de `globals_storage_tests` y toda la suite `--lib`
pasan (6977 correctas, 3 ignoradas). La fila de límites sigue parcial porque
la auditoría de trabajo y memoria de todas las rutas JBIG2/CCITT continúa.

JBG-02/JBG-04, referencias de diccionarios y tablas: al construir las
entradas de una región de texto o de otro diccionario, `referred_symbols`
recorría dos veces las referencias y clonaba los símbolos exportados sin
cargar Work; `referred_tables` recorría las referencias sin cargarlo. Ahora
reserva dos unidades por referencia para símbolos, una por símbolo clonado
y una por referencia para tablas. Una prueba RED/GREEN con dos referencias
fija Work 3/4 para símbolos y 1/2 para tablas; la prueba de refinamiento de
un símbolo real pasa con Work 475/476 tras sumar cuatro unidades a su límite.
Los 71 contratos públicos JBIG2 pasan. Las filas de diccionario y texto
siguen parciales por las variantes normativas señaladas arriba.

CCF-03, modo T.6 sin compresión entre filas: [T.6 §2.3.1 y tabla 4](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items)
exigen concatenar el final de una línea con el principio de la siguiente.
Dos vectores propios de códigos de tabla 4 comprueban cinco píxeles blancos
en tres filas de ancho 2 y una salida de cuatro blancos repartidos entre
cuatro filas de ancho 1. El segundo fallaba en RED: el bit de relleno restante
se interpretaba como fin de datos aunque el estado guardara píxeles pendientes.
La ruta ya los emite antes de aplicar el cierre por relleno. Se prueban
`Rows=0`, salida 4/5 y truncamiento; con `EndOfBlock=false`, `Rows=4`
termina tras cuatro líneas aunque la palabra codifique la quinta, según
[PDF Reference 1.7 §3.3.5](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf).
El decoder de `oxiarc-tiff` 0.4.2 comprueba que cada palabra sin compresión
quepa dentro de una sola fila, de modo que no es oráculo independiente para
este cruce. La evidencia es normativa y autocontenida; sigue faltando un
segundo decoder que acepte el caso.

JBG-07, plantillas aritméticas de halftone: el generador del subconjunto
Annex H permite seleccionar las plantillas 0, 2 y 3 sin cambiar los bytes
comprimidos. La ruta pública, `jbig2dec` 0.20 y Poppler 24.02.0 coinciden
byte a byte en los tres raster P4 de 64×56: respectivamente 422, 433 y 428
bits negros, con SHA-256 `ebb9c3172b4ae788e2f4fd88fbefbcd8e6126ca3555ae73ec71800bd18b3fd63`,
`7c29eb8f1e719ad996d6a93532ffd7033f082a8a68c16bcef3df338736c97f3d`
y `f6d260aaaa5e19eb67254d4a2a23c29305ea232db8fa6a78502f8a01471d110e`.
Con HENABLESKIP y grid desplazado, las plantillas 2 y 3 coinciden entre la
ruta pública y `jbig2dec` (303 y 329 bits; SHA-256
`71b0a053dcbc90e1be22d3c999051b7d9ea48d6d43b1aaf684602cd7dedaf7a9`
y `efe59556f3deb580646850abcebf68fb1913632bda3f5d5992b7d45f8b950d4e`).
Poppler informa 2 o 3 bytes sobrantes en esas variantes y entrega raster
distintos. La plantilla 0 con skip deja bytes aritméticos sin consumir y
la ruta pública la rechaza; Poppler también informa 3 bytes sobrantes,
mientras `jbig2dec` entrega una imagen. Por ello las variantes con skip son
sondas diferenciales de alcance limitado, no evidencia de conformidad plena.
JBG-07 sigue parcial hasta disponer de streams con skip codificados para la
máscara real y concordancia independiente.

API-06, límite absoluto de Flate: la suite de integración detectó que la
ruta acotada devuelve `Work limit exceeded (268435456)` para un flujo que
expande más de 256 MiB, mientras la ruta heredada devuelve el límite de
salida de 256 MiB. La ruta acotada carga una unidad de Work por despacho del
filtro y una por byte producido; ambos recursos tienen límite de 256 MiB.
La prueba acepta cualquiera de los dos errores para la ruta acotada y sigue
exigiendo el error de salida en la heredada. La prueba focal pasa; el límite
de tamaño continúa aplicado.
La suite completa del paquete con compresión terminó con código 0 tras
ajustar la aserción (`cargo test --offline --jobs 4 -p oxidize-pdf --features
compression --quiet`); también pasan formato, Clippy con `-D warnings` y
`git diff --check`. Esta validación no cierra las filas parciales de la matriz.

CCF-03, amplitud diferencial Group 4: la prueba basada en `fax` cubre ahora
138 anchos (1–129 y nueve límites adicionales hasta 1728), 12 filas
cambiantes por ancho y ambas polaridades `BlackIs1`; el codificador y el
decodificador de `fax` comprueban antes su propia ida y vuelta. El caso focal
pasa. Activar `GROUP3OPT_UNCOMPRESSED` o `GROUP4OPT_UNCOMPRESSED` en el
generador libtiff existente produjo los mismos 110 strips; ese ensayo no
aporta un oráculo para los códigos de extensión sin compresión.
El lector libtiff 4.5.1, aplicado a un TIFF temporal con un código T.6
sin compresión que cruza filas, informa `Uncompressed data (not supported)`;
su raster de recuperación no cuenta como contraste independiente.

JBG-02, fin de diccionario Huffman: [T.88 §7.1](https://www.itu.int/rec/T-REC-T.88-201808-I/en)
define que la carga del segmento termina en un límite de byte y que los bits
de relleno del último byte no se examinan. La ruta acotada terminaba los runs
de exportación y aceptaba un byte completo adicional dentro de la longitud
declarada del diccionario. Una regresión pública inserta `0x5a` al final del
segmento 17 de `huffman-export-first-page.jb2` y ajusta su longitud de 12 a
13; falló en RED y pasa al exigir que, tras alinear el lector al siguiente
byte, no quede carga. El fixture original sigue decodificando. `jbig2dec`
0.20 tolera el byte extra, por lo que ese decodificador no valida el rechazo
estricto. JBG-02 continúa parcial por las variantes indicadas en la matriz.

JBG-04, fin de región de texto Huffman: el cierre común de `Entropy`
solo comprobaba los bloques aritméticos. Una segunda regresión pública
añade `0x5a` a la región de texto 18 del mismo fixture y actualiza su
longitud de 45 a 46 bytes; falló en RED y pasa al exigir que el lector
Huffman alcance el último byte utilizado. Se ignoran los bits de relleno
del byte final conforme a T.88 §7.1. La comprobación también se aplica
a diccionarios Huffman con refinamiento que usan el mismo lector. Pasan
los 75 contratos públicos JBIG2, 6979 pruebas de biblioteca (3 ignoradas),
formato, Clippy y `git diff --check`. JBG-04 sigue parcial por las
variantes de refinamiento y color de la matriz.
La suite completa del paquete con compresión terminó con código 0 después
de ambas comprobaciones de cierre Huffman, incluidos integración y
documentación.

JBG-03, región genérica de cero filas: un segmento de longitud indeterminada
puede declarar cero filas reales y cuerpo codificado vacío; el contrato
existente conserva ese caso. La rama `height=0` aceptaba además bytes de
entropía y devolvía un bitmap vacío sin examinarlos. Una regresión con
un byte `0x7f` antes del marcador MMR falló en RED y pasa al rechazar carga
codificada cuando no hay filas. Los tres contratos focales de regiones
genéricas indeterminadas pasan. El caso acota el framing de cero filas;
la suite completa con compresión terminó con código 0 después del cambio,
con 6980 pruebas de biblioteca correctas y 3 ignoradas. JBG-03 sigue
parcial por las demás variantes de longitud y terminación.

JBG-03, cierre MMR de región genérica con longitud conocida: [T.88 §6.2.6](https://www.itu.int/rec/T-REC-T.88-201808-I/en)
permite omitir el EOFB cuando el tamaño codificado se conoce, pero también
permite incluirlo dentro de esa longitud. La ruta genérica usaba el decoder
T.6 hasta completar las filas y descartaba cualquier byte restante. Una
mutación pública del segmento genérico auxiliar de 1×1 añade `0x5a` tras
la fila y aumenta la longitud de 19 a 20; falló en RED y ahora se rechaza.
Otra variante añade el EOFB de 24 bits inmediatamente después del código
de fila, con relleno hasta el siguiente byte, y conserva el raster. La
ruta específica de región genérica comprueba el EOFB opcional y exige el
fin de la carga cuando el marcador está ausente. Pasan
los 77 contratos públicos JBIG2 y 6980 pruebas de biblioteca (3 ignoradas).
JBG-03 sigue parcial por los demás casos de framing y terminación.
El modo reproducible `--generic-eofb` de
`generate_jbig2_auxiliary_oracle.py` genera PDF SHA-256
`eac6ea32b3f079f6843cde4521f32eebc9a49c9654f2a82e3740d0f9d1230097`
y stream JBIG2 SHA-256
`433404ef66e1af645e491a642afab029b294c8d8dec45ecc24d158082ea5ee86`.
`qpdf --check` acepta el PDF y Poppler 24.02.0 extrae un PBM 1×1 con
el píxel negro; `jbig2dec` 0.20 no implementa la región genérica
intermedia de este fixture, así que no es un segundo oráculo aquí.
La suite completa del paquete con compresión terminó con código 0 tras
este cierre MMR; también pasan formato, Clippy y `git diff --check`.

JBG-07, EOFB obligatorio en planos MMR de halftone: T.88 §6.2.6 distingue
estos planos, cuyo tamaño codificado se desconoce hasta encontrar EOFB, de
las regiones genéricas de longitud conocida. Los strips libtiff congelados
ya incluyen el marcador. Dos mutaciones públicas alteran el EOFB del único
plano y del segundo plano de una región de dos planos; ambas se rechazan
por `InvalidData` mientras los cinco contratos `libtiff_mmr_halftone*`
siguen pasando. La ruta actual ya exigía el marcador mediante
`EndOfBlock=true` y `Rows=0`; no hizo falta cambiar la decodificación.

JBG-08, MMR de diccionario de patrones con longitud conocida: T.88 §6.2.6
permite omitir EOFB porque el tamaño del bloque se obtiene del segmento.
Una mutación del strip libtiff de dos patrones 1×1 retiene el nibble de
datos `0x5` y el relleno de cero del byte `0x50`, elimina los 24 bits de
EOFB y reduce la longitud declarada del segmento de 11 a 8 bytes. La ruta
pública produce el mismo raster de página `0x40`; Poppler 24.02.0 procesa
el PDF sin advertencias y renderiza P4 2×1 con raster `0x40`. Otra mutación
añade `0x5a` al bloque MMR sin EOFB y aumenta la longitud a 9: la ruta
acotada la rechaza; con EOFB, salta ese byte restante. El fixture mayor de
16 patrones 4×4 también conserva el raster al retirar su EOFB de los bits
530–553, rechaza un byte posterior sin marcador y lo salta con marcador. El modo
reproducible `pattern_no_eofb` de
`generate_jbig2_mmr_halftone_oracle.py` produce PDF SHA-256
`3dcfdfd999c896c393aa98c4a76a4fa7cb54ae00329280881c170fcdddd2c4f8`
y stream JBIG2 SHA-256
`d123868d63316e6e536bb6c1208630ce5bb12beee80fbd0df9de4f9be95c12ce`;
`qpdf --check` pasa. Esto comprueba EOFB opcional en dos tamaños concretos
de diccionario y la distinción de bytes posteriores según la presencia del
marcador; JBG-08 sigue parcial.

JBG-02, bitmap colectivo Huffman sin compresión: T.88 §6.5.9 establece
que `BMSIZE=0` almacena las filas sin MMR y exige de cero a siete bits de
relleno cero al final de cada fila. Una variante pública del fixture de
diccionario con bitmap MMR selecciona la tabla estándar B.1, reduce las
referencias de tablas personalizadas de tres a dos, codifica `BMSIZE=0`
y almacena un símbolo de 2×1 como `0x80`. Conserva el raster `0x80`.
Al cambiar solo el último bit del bitmap bruto a `0x81`, la ruta anterior
aceptaba el mismo símbolo (RED). Ahora valida el último byte de cada fila
y rechaza `nonzero collective bitmap row padding` (GREEN). Una segunda
variante desplaza la tabla de alturas a dos filas y añade una fila bruta
blanca `0x00`: decodifica; cambiar únicamente su relleno a `0x01` se
rechaza aunque esa fila quede fuera de la página visible. Al ampliar página
y región de texto a 2×2, dos filas negras `0x80, 0x80` producen exactamente
el raster `0x80, 0x80`, y `0x81` en la segunda fila se rechaza. Una tercera
variante desplaza la tabla de
anchos de 2 a 8 píxeles y acepta `0xff` como ocho píxeles válidos sin
relleno, con raster visible `0xc0`. Pasan 77
contratos públicos JBIG2, 6980 pruebas de biblioteca con compresión (3
ignoradas), formato, Clippy y `git diff --check`. La fila JBG-02 sigue
parcial por más clases, tamaños, refinamientos y agregaciones.

JBG-12, perfiles de página duplicados en acceso aleatorio: T.88 §7.4.12
prohíbe más de un segmento de perfiles asociado a la misma página. La
validación de cabeceras ya detectaba el segundo perfil en organización
secuencial, pero en organización aleatoria inspeccionaba todas las
cabeceras antes de procesar los cuerpos, cuando `page_profiles` todavía
estaba vacío. Una variante pública con perfiles 2 y 3 para la página 1
devolvía `Ok` en RED. `process_profiles` comprueba ahora el mapa en el pase
de datos, antes de reservar la lista de perfiles, y la misma variante
falla con `duplicate page profiles segment`;
el caso secuencial también se verifica. Un archivo aleatorio de dos páginas
con un perfil global y un perfil propio distinto por página conserva ambas
páginas byte a byte frente al fixture sin perfiles. JBG-12 sigue parcial por las demás
variantes de perfiles y extensiones. Pasan 77 contratos públicos JBIG2,
6980 pruebas de biblioteca con compresión (3 ignoradas), formato, Clippy
y `git diff --check`.

JBG-03/JBG-07/JBG-08, bits y bytes sobrantes tras MMR: T.88 §6.2.6
ordena consumir un número entero de bytes y permite saltar bits del último
byte; su nota 2 permite saltar los bytes que restan en un bloque de tamaño
conocido cuando EOFB ya terminó el bitmap. La ruta genérica rechazaba en
RED un byte `0x5a` después de EOFB. Ahora lo acepta y conserva el raster,
pero sigue rechazando el mismo byte cuando falta EOFB. También salta los
bits finales no nulos de un bloque genérico de una fila, con y sin EOFB,
y de un plano MMR de halftone; el EOFB obligatorio de halftone y el corte
entre planos siguen comprobados. Los diccionarios MMR de patrones pequeños
y grandes aceptan el byte posterior solo cuando incluyen EOFB.
`--generic-eofb-trailer` de `generate_jbig2_auxiliary_oracle.py` reproduce
un PDF SHA-256
`15a01aef6f6ced8ae6544bd2a1872a9c774f611f5eaf293e4f1b05c6854d456d`
y stream JBIG2 SHA-256
`f46f9f6cc80cdedfde9881c88d799599724630199811c9ac4f771d1702c0f3d8`.
`qpdf --check` pasa y Poppler 24.02.0 renderiza P4 1×1, raster `0x80`,
sin advertencias. Poppler también renderiza el mismo raster al cambiar
los bits finales tras EOFB de `0x80` a `0xff`, y P4 2×1, raster `0x40`,
al cambiar el relleno del plano halftone de `0x10` a `0x1f`. La prueba
pública conserva el rechazo de bytes completos adicionales sin EOFB.
Pasan 77 contratos públicos JBIG2, 6980 pruebas de biblioteca con
compresión (3 ignoradas), formato, Clippy y `git diff --check`. Estas
variantes no cierran las tres filas de la matriz.

JBG-06, `BMSIZE` Huffman y EOFB: el fixture de diccionario con bitmap
colectivo MMR usa una tabla personalizada que codifica tamaño 5 para
`26 aa 00 20 02`; el EOFB empieza en el bit 15. Una variante desplaza
esa tabla a tamaño 2 y retira los últimos tres bytes: el símbolo y la
página no cambian. Otra la desplaza a tamaño 6 e inserta `0x5a` tras el
EOFB: el mismo raster se conserva. Una tercera usa tamaño 3 sin EOFB e
inserta `0x5a`: se rechaza. El contrato público separa así las tres
ramas de T.88 §6.2.6 dentro del diccionario de símbolos, además de
las regiones genéricas y de los diccionarios de patrones. No hay un
oráculo externo positivo para estas mutaciones del fixture de símbolos;
pasan 78 contratos públicos JBIG2, formato y `git diff --check`. La fila
JBG-06 sigue parcial.

JBG-11/JBG-14, maximum stripe size cero: T.88 §7.4.8.6 hace opcionales
los segmentos `End of stripe` cuando la altura de página es conocida;
sin esos segmentos, el máximo de tamaño cero no restringe ninguna stripe.
También mide la primera stripe desde la fila cero, por lo que una página
de altura desconocida que termina en la fila cero cumple ese máximo. La ruta
acotada rechazaba ambos casos antes de decodificar. Un contrato público
comprueba las dos páginas de 8×1, rechaza un end row de uno con máximo cero
y verifica que un máximo declarado de 32 767 no obliga a reservar 32 767
filas: la página de una sola fila pasa con 20 000 bytes de presupuesto de
asignación. La página de altura conocida y máximo cero, embebida en PDF
sin marcador `End of page`, renderiza P4 8×1 con raster `0x00` en Poppler
24.02.0; `qpdf --check` acepta ese PDF. El generador reproducible
`generate_jbig2_zero_stripe_oracle.py` y los hashes del PDF y stream
constan en `provenance.json`. Poppler emite `invalid width/height`
para la variante de altura desconocida aun cuando su PDF declara `Height 1`;
por ello esa variante se fundamenta en la regla de T.88 y no en Poppler.
Pasan 79 contratos públicos JBIG2. JBG-11 y JBG-14 siguen parciales.

JBG-12, comentarios de dos bytes: T.88 §7.4.15.2 exige caracteres
ISO/IEC 10646 UCS-2. La ruta acotada validaba los terminadores de pares
pero aceptaba las unidades sustitutas `D800–DFFF`, que no representan
caracteres UCS-2. Un contrato público de página completa falló en RED
para sustitutas altas y bajas en nombre o valor; ahora esas unidades se
rechazan y U+0438 se conserva. Los casos negativos anteriores de
terminadores también incluyen una página válida, para que un error por
"no decoded page" no cuente falsamente como validación del comentario.
JBG-12 permanece parcial por los demás perfiles y extensiones.
Pasan 80 contratos públicos JBIG2, 6980 pruebas de biblioteca con
`compression` (3 ignoradas), formato, Clippy y `git diff --check`.

CCF-02/03, valores extremos de `K`: PDF 1.7 tabla 3.9 exige que el
decoder distinga el signo de `K` pero no valores positivos diferentes.
El corpus libtiff de 110 strips compara ahora los 44 casos Group 3 mixtos
también con `K=i64::MAX` y los 22 casos Group 4 con `K=i64::MIN`; ambos
extremos conservan las filas esperadas en las combinaciones de EOL,
alineación y `Rows` del corpus. Esto amplía la evidencia diferencial sin
cerrar CCF-02/03.

CCF-05, ancho y memoria temporal: la ruta acotada rechazaba una fila
Group 4 de 500 000 píxeles aun con presupuesto suficiente, porque el tope
interno de 4 MiB para scratch se aplicaba también a llamadas con
`DecodeBudget`. Una prueba RED/GREEN usa el código T.6 V(0) de una fila
blanca: scratch 4 500 016 bytes, output 62 500 bytes y trabajo 500 008
unidades. Los tres límites exactos pasan; uno menos en cada recurso falla.
La API sin presupuesto conserva el tope de 4 MiB. CCF-05 sigue parcial
por las demás geometrías y combinaciones de recursos.
Pasan 6981 pruebas de biblioteca con `compression` (3 ignoradas), 80
contratos públicos JBIG2, formato, Clippy y `git diff --check`.

JBG-03/JBG-14, ancho MMR bajo presupuesto: las regiones JBIG2 cargaban
scratch al `DecodeBudget` antes de invocar el helper T.6, pero ese helper
aplicaba además el tope fijo de 4 MiB porque no recibía el presupuesto.
Un contrato público RED con una región MMR inmediata de 500 000×1
mostró el rechazo `working buffers exceed`; ahora el límite de scratch
es explícito en el helper y no se repite cuando el llamador ya cargó
la memoria. La página blanca decodifica 62 500 bytes exactos; con
`max_allocation_bytes=4 000 000` se rechaza por Allocation. La ruta
CCITT sin presupuesto conserva su tope fijo. JBG-03/JBG-14 siguen
parciales por las otras dimensiones, sintaxis y presupuestos.
Pasan 81 contratos públicos JBIG2, 6981 pruebas de biblioteca con
`compression` (3 ignoradas), formato, Clippy y `git diff --check`.

JBG-07/JBG-08, tres patrones MMR rectangulares: un generador C propio
usa libtiff para codificar un bitmap colectivo de tres patrones 2×3
(blanco, negro y diagonal) y dos planos 3×1. El grid halftone selecciona
los índices `[2,0,1]`; el stream JBIG2 produce filas nativas
`8c 4c 8c` y samples PDF `73 b3 73`. `qpdf --check` acepta el PDF;
Poppler 24.02.0 `pdfimages -png` extrae una imagen 1-bit de 6×3 con
scanlines descomprimidas `00 73 00 b3 00 73`, idénticas al contrato
público con Output 3/2. Código fuente MIT, cuatro strips, stream, PDF y
PNG tienen hashes en `provenance.json`. La comparación se hizo sobre
el XObject extraído; `pdftoppm` rasteriza la página y dio otros bytes,
que no se usan como oráculo de samples. Las filas JBG-07/JBG-08 siguen
parciales por otras geometrías y combinaciones.
Un cuarto strip libtiff sustituye el plano bajo para producir el índice
3, fuera del diccionario de tres patrones; la ruta pública lo rechaza
con `halftone pattern index out of range`, sin devolver imagen parcial.
Pasan 82 contratos públicos JBIG2, formato, validación JSON de
`provenance.json` y `git diff --check`; la biblioteca completa conserva
su última ejecución verde de 6981 pruebas con 3 ignoradas.

JBG-07, grid halftone vacío: T.88 §6.6.5 recorre las celdas existentes
y puede producir un bitmap regional con píxel predeterminado cuando HGW=0.
Dos PDFs deterministas con patrón MMR de libtiff, grid 0×1 y dos
patrones separan un bitplane MMR con EOFB y uno aritmético terminado
en `ff ac`. Antes ambos fallaban en RED por `zero bitmap dimension`.
La ruta acotada devuelve bitmap nativo `00` para una página 2×1;
el filtro público PDF devuelve samples `ff` con límite Output 1 y
rechaza Output 0 en ambas variantes. T.88 §6.2.6 y Annex C exigen EOFB para el bitplane MMR, porque el
byte count no se conoce de antemano; un payload MMR vacío se rechaza,
igual que EOFB alterado y terminación MQ inválida. `qpdf --check`
acepta ambos PDFs. Poppler 24.02.0 extrae samples `ff` de ambos,
pero advierte tres bytes extra con el EOFB MMR; `jbig2dec` 0.20
rechaza la imagen de ancho cero. Ninguno demuestra conformidad MMR
para este caso límite. Fuentes y SHA-256 constan en `provenance.json`.
JBG-07 sigue parcial por este desacuerdo y otros oráculos.

JBG-07/JBG-08, rutas públicas heredadas: `decode_pattern_dict` calculaba
`GRAYMAX + 1` en `u32`, con pánico para `u32::MAX` antes de comprobar
dimensiones. Un test RED demostró el pánico; ahora devuelve un error
de sintaxis. `HalftoneRegionFlags::from_bytes` aceptaba una cabecera
de 17–20 bytes y sustituía por cero los componentes ausentes del vector
del grid. Ahora exige los 21 bytes de T.88 §7.4.5.1 y la ruta JBIG2
heredada comprueba esa longitud antes de avanzar al bitplane. La misma
API convertía los operadores reservados 5–7 en OR y aceptaba HTEMPLATE
o HENABLESKIP activos con HMMR=1, aunque §7.4.5.1.1 exige cero; ahora
los rechaza. Estas correcciones protegen la ruta heredada; la ruta
acotada ya validaba esos campos de segmento. Pasan 25 pruebas del módulo
halftone, 58 del módulo JBIG2 heredado y 83 contratos públicos JBIG2.
JBG-07/JBG-08 siguen parciales por la cobertura de bitplanes, patrones
y oráculos pendientes.

JBG-08, sintaxis del diccionario de patrones en la API pública:
`PatternDictFlags::from_bytes` aceptaba los bits 3–7 reservados,
HDTEMPLATE no nulo con HDMMR=1 y ancho/alto de patrón cero. T.88
§7.4.4.1.1–3 exige que esos campos sean cero o positivos según
corresponda. Un test RED confirmó la aceptación; el parser ahora
rechaza los tres casos. Dos pruebas previas de lectura de flags usaban
dimensiones cero no válidas y se corrigieron a 1×1. Pasan 26 pruebas
focales de halftone, 58 del módulo JBIG2 heredado, 83 contratos
públicos JBIG2, Clippy, formato y `git diff --check`. La fila JBG-08
sigue parcial por variantes de bitmap, límites y oráculos pendientes.

JBG-07/JBG-14, un solo patrón: con HNUMPATS=1, T.88 §6.6.5
produce HBPP=0 y no hay bitplanes de grid. La ruta acotada aún
reservaba bitmap previo, índices y máscara del grid antes de componer.
Un test RED comprobó que 129 bytes de Allocation bastan para el
bitmap de salida 1×1 pero la ruta exigía 519; ahora dibuja las celdas
directamente y carga el recorrido y los píxeles compuestos al Work
compartido. Se conserva el descarte de celdas HSKIP. Un fixture
reproducible de página 4×1 repite un patrón MMR 2×1 blanco/negro
en un grid 2×1 sin payload de bitplane: la ruta pública devuelve
bitmap nativo `50`, y `pdfimages -png` de Poppler 24.02.0 extrae
samples PDF `af`, con `qpdf --check` limpio. Fuente y hashes están en
`provenance.json`. JBG-07/JBG-14 siguen parciales por otros conteos
y geometrías.

JBG-07/JBG-14, almacenamiento de HSKIP: la ruta acotada reservaba
una máscara de un byte por celda aun con HENABLESKIP=0. Un límite
Allocation de 544 bytes falló en RED para una región MMR 1×1 con dos
patrones, cuyo coste anterior era 673; ahora la máscara se crea solo
cuando HENABLESKIP=1. La misma opción pasa a la decodificación
aritmética y al recorrido de renderizado, conservando la semántica
de skip. Pasan 13 pruebas focales de halftone y 84 contratos públicos
JBIG2, incluidos los vectores de skip aritmético. JBG-07/JBG-14
siguen parciales por otras variantes y presupuestos.

CCF-01, tablas de carreras T.4: el generador MIT
`generate_ccitt_run_table_libtiff.c` produce 206 strips Group 3 1D de
2561×1 mediante libtiff 4.5.1, uno por carrera inicial blanca o negra
de longitud 1–63 y cada múltiplo de 64 hasta 2560. La prueba
`group3_run_tables_match_libtiff_for_terminal_and_makeup_lengths`
compara todos los bytes decodificados con los píxeles fuente y pasa.
El archivo se regeneró dos veces con resultado idéntico; SHA-256 del
generador `19a1427806768d3f1dceca3d0da9c1f5cbae06ee0065bf6fc227a6519f741c69`
y de los strips `5354b57fd50742a363c313363bb605d9988322988cf4ca5a517b1f3631c79cd5`.
Una regresión T.4 adicional codifica blanco 3, negro 0 y blanco 5, seguida
de una fila 2D que usa Pass sobre las dos transiciones en x=3; produce dos
filas blancas exactas. La verificación de cada palabra de maquillaje
emitida y las demás combinaciones siguen pendientes; esta evidencia no
cierra CCF-01.

CCF-04/05, corte de filas y polaridad en el corpus libtiff: la prueba
`group3_and_group4_match_libtiff_across_widths_and_row_patterns` ahora
decodifica prefijos de 1, 6 y 12 filas para anchuras 1, 9 y 33 de Group 3
1D, Group 3 mixto y Group 4, con `EndOfBlock=false` y `BlackIs1=false`.
Comprueba cada byte contra los píxeles fuente invertidos, conservando en
cero el relleno de las filas de anchura no múltiplo de ocho, y rechaza un
límite de salida un byte menor. La prueba focal pasa sobre los strips
generados por libtiff 4.5.1. CCF-04/05 siguen parciales por las variantes
de terminación, recuperación y límites aún sin matriz completa.

CCF-01/02, RTC exacto: [T.4 §4.1.4 y §4.2.4](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.4-200307-I%21%21PDF-E&lang=e&type=items)
definen seis EOL consecutivos para Group 3 1D, o seis EOL+1 consecutivos
para el modo mixto. El relleno puede preceder al primer EOL tras la última
línea de datos; no forma parte de las cinco palabras siguientes. La prueba
`group3_rtc_requires_consecutive_eol_words_after_initial_fill` confirmó en
RED que la ruta aceptaba un cero extra entre palabras RTC. Ahora exige
exactamente once ceros y un uno en cada palabra posterior a la primera,
seguido del tag 1 cuando `K>0`. La prueba y las 48 pruebas CCITT focales
pasan. CCF-01/02 continúan parciales por el resto de la matriz.

JBG-12, flags de extensiones: [T.88 §7.4.14–15](https://www.itu.int/rec/T-REC-T.88-201808-I/en)
separa `Necessary` (bit 31) y `Dependent` (bit 30) del identificador de
formato. `process_extension` comparaba los 32 bits completos, así que
trataba un comentario con `Dependent=1` como extensión desconocida y
aceptaba una pareja nombre/valor mal terminada; el test interno falló en
RED con `0x60000000`. Ahora compara el identificador sin esos dos flags
y mantiene el valor íntegro para el error tipado de extensión necesaria
desconocida. La ruta pública acepta comentarios de uno/dos bytes con
`Dependent`, `Necessary` o ambos, y rechaza sus terminadores incompletos.
JBG-12 sigue parcial por otros tipos y casos normativos.

JBG-01/JBG-12, perfiles en organización embebida: T.88 §7.1 permite que
los cuerpos no sigan el orden físico de números de segmento en esa
organización. El contrato público ahora coloca `Page information` número
1 antes del perfil global número 0 en los bytes, seguido de `End of page`
número 2. La ruta ordena los cuerpos por número y obtiene una página
completa; la regla de que el perfil global sea el primero se aplica al
orden lógico. La prueba focal pasa. Aún faltan más órdenes y perfiles.

JBG-12, codificación genérica por perfil: las tablas F.2–F.8 de T.88
restringen MMR, codificación aritmética y tamaño de plantilla. Un contrato
público RED aceptaba MMR bajo perfil 2. La ruta acotada ahora conserva
en la metadata la codificación de cada región genérica y valida los
perfiles globales y de página, incluido un perfil tardío en organización
secuencial y de acceso aleatorio. Los casos positivos de MMR usan 4/5
y los negativos 2/3/6/8; la plantilla aritmética de 10 píxeles pasa en
1/2/3 y falla en 4/5/7/8. Las reglas de codificación también admiten
MMR bajo 7 y esa plantilla aritmética bajo 6, pero los casos de una sola
stripe no prueban conformidad completa de esos perfiles. La plantilla
de 16 píxeles sin extensión se acepta en 1/2
y se rechaza en 3/6/8. La plantilla extendida se acepta en 1 y se
rechaza en 2, según la nota final del anexo F que conserva el límite
de cuatro píxeles adaptativos para el perfil 2. Quedan sin verificar las
otras restricciones de perfiles, incluidas las de stripes, HSKIP,
codificación numérica y tipos de región; JBG-12 sigue parcial.

JBG-12, otras restricciones de perfiles: las tablas F.3–F.8 prohíben
`HSKIP` en regiones halftone. El primer fixture con `HSKIP=1` mezcla
diccionario de patrones MMR y plano aritmético: tras aplicar las
restricciones genéricas a ambas rutas, se rechaza bajo perfiles 2–7
por el modo de codificación y bajo 8 por exigir solo genérico; solo
el perfil 1 lo acepta. Un contrato separado usa patrones y plano
aritméticos con plantilla de 13 píxeles, compatible con perfil 3:
se acepta bajo 1 y se rechaza específicamente por `HSKIP` bajo 3,
incluido un perfil de página tardío en organización embebida y aleatoria.
Un fixture MMR halftone sin `HSKIP` se aceptaba bajo perfil 8 en RED;
ahora se rechazan segmentos de diccionario de símbolos, texto, patrones,
halftone y tablas Huffman bajo ese perfil, incluidos los que preceden a
su perfil de página. La restricción de stripes se cubre a continuación;
la codificación numérica sigue pendiente. JBG-12 continúa parcial.

JBG-12, mínimo de stripes por perfil: las tablas F.6–F.8 exigen al
menos dos stripes por página. El contrato público RED aceptaba una
página de dos filas declarada striped pero sin frontera bajo el perfil
6. `finish_document` valida ahora cada página frente a perfiles
globales y locales tras cerrar su raster. Para altura conocida, una
frontera anterior a la última fila deja dos stripes; una frontera en
la última fila no. Para altura inicialmente desconocida hacen falta
dos segmentos `End of stripe`, pues el último fija el final de página.
Los casos positivos cubren perfiles 6/7/8 con una frontera interna y
perfil 6 con dos fronteras de altura desconocida; un perfil de página
tardío también se rechaza cuando falta la segunda stripe. La regla
comparte el cierre del archivo autónomo y la ruta PDF. Las demás
restricciones de perfiles y la matriz general siguen parciales.

JBG-12, regiones inmediatas en perfiles de poca memoria: las tablas
F.6/F.7 prohíben regiones intermedias. Un fixture con región genérica
intermedia consumida por un refinamiento inmediato se rechazaba solo
por una regla posterior de codificación, sin validar esta restricción
del perfil. El contrato RED exigió el error de región intermedia para
perfiles globales 6/7. `validate_segment_header` comprueba los cuatro
tipos intermedios 4/20/36/40 antes de decodificarlos; `process_profiles`
revisa la metadata cuando el perfil de página llega después de la región.
El contrato cubre organización embebida y acceso aleatorio. Quedan la
exclusión de texto frente a genérico/halftone dentro de cada stripe, la
agregación de refinamiento y las reglas de codificación numérica.

JBG-12, exclusión de regiones por stripe en perfiles 6/7: F.6/F.7
prohíben compartir una stripe entre texto y regiones genéricas o
halftone. Un contrato público RED combinó un texto Huffman válido y
una región genérica MMR en la primera stripe de una página de dos
stripes; el perfil 7 aceptaba el documento. `PageBuffer` guarda ahora
las clases de región inmediata vistas en la stripe actual y conserva
si hubo mezcla al cerrar cada frontera. El cierre de documento rechaza
la mezcla bajo perfil 6/7, incluso cuando el perfil de página se
declara después. El mismo texto con la región genérica en la segunda
stripe pasa. Otro contrato combina texto y halftone MMR sin `HSKIP`:
la mezcla falla y las regiones separadas por `End of stripe` pasan.
Quedan otras restricciones del anexo F y el resto de la matriz.

JBG-12, modo numérico en diccionarios y texto: F.2/F.3/F.6 exigen
aritmética y F.4/F.5/F.7 exigen Huffman. Un contrato público RED
aceptaba un diccionario Huffman de `custom-text-globals.jb2` bajo perfil
2. La ruta registra ahora `uses_huffman` por segmento de diccionario
de símbolos y de texto, valida el perfil activo antes de decodificar
y revisa esa metadata al recibir un perfil de página tardío. El
contrato rechaza Huffman bajo perfil 2 y texto Huffman bajo perfil de
página 2 tardío; rechaza también un diccionario aritmético de
`context-reuse-globals.jb2` bajo perfil 4. Los mismos fixtures pasan
bajo perfil 1, el texto/diccionario Huffman pasa bajo 4/5 y los
diccionarios aritméticos pasan bajo 2 en una página en blanco. Aún
faltan otras combinaciones de codificación numérica y el resto de
la matriz; JBG-12 sigue parcial.

JBG-12, `REFAGGNINST` en perfiles 6/7: F.6/F.7 exigen que cada símbolo
de un diccionario con `SDREFAGG=1` use exactamente una instancia. Un
contrato público RED aceptaba el fixture Huffman de agregación de dos
instancias bajo un perfil 7 de página declarado tarde. El decoder
comprueba ahora el número de instancias en el punto de lectura del
símbolo si el perfil está activo y guarda si hubo alguna agregación
múltiple para validarla contra perfiles tardíos. El fixture de una
instancia pasa en ambos órdenes; el de dos falla en ambos. El corpus
positivo/negativo disponible prueba la rama Huffman con perfil 7;
faltan variantes aritméticas bajo perfil 6 y otros casos de diccionario.
JBG-12 y la matriz general permanecen parciales.

JBG-12, coordenadas AT del perfil 8: F.8 limita la coordenada vertical
de cada píxel adaptativo de la plantilla genérica extendida al rango
0..−31. Un contrato público RED aceptaba `Y=−32` bajo perfil 8;
`Y=−31` era el caso positivo de frontera. La ruta acotada registra si
algún AT excede el rango, lo rechaza con perfil 8 activo y vuelve a
comprobarlo cuando el perfil de página llega después del segmento.
El stream con `Y=−32` sigue siendo aceptado bajo perfil 1, que no
impone ese rango. Quedan otras variantes del perfil y filas de la
matriz sin evidencia exhaustiva; JBG-12 continúa parcial.

JBG-12, codificación genérica en patrones y halftone: T.88 §6.7.5
decodifica el bitmap colectivo del diccionario de patrones con el
procedimiento genérico; §6.6.5 y anexo C hacen lo mismo con los planos
de índices halftone. Los perfiles 2/3/6 exigen aritmética y 4/5/7
exigen MMR para esas invocaciones. Un contrato público RED aceptaba un
diccionario MMR bajo perfil 2. `process_pattern_dict` y
`process_halftone_region` aplican ahora la misma validación que las
regiones genéricas y guardan el modo en metadata para perfiles de
página tardíos. El corpus prueba rechazo MMR bajo 2 y aceptación bajo
4 en un fixture halftone; otro fixture con plano aritmético se rechaza
bajo 4, también si su perfil llega después. El plano aritmético usa un
grid de dos celdas sin `HSKIP` y se decodifica bajo perfil 1. Quedan
combinaciones aritméticas de patrones y otras geometrías por contrastar;
JBG-12 y JBG-07 siguen parciales.

JBG-12, plantillas de bitmaps de símbolos: T.88 §6.5.8.1 invoca el
procedimiento genérico para los símbolos directos (`SDREFAGG=0`). El
perfil 3/6 restringe ese procedimiento a plantillas de 10/13 píxeles.
Un contrato público RED aceptaba el diccionario aritmético válido de
`arithmetic-new-symbol-pair-0-page.jb2` con plantilla de 16 píxeles
bajo perfil 3. La ruta aplica ahora `profile_allows_generic` también a
este tipo de diccionario y guarda su plantilla para perfiles de página
tardíos. El caso de 16 píxeles falla con perfil 3 temprano/tardío y
pasa bajo 1/2. Una variante de 13 píxeles con un AT, los mismos conteos
y MQ se acepta bajo 3. Falta corpus diferencial adicional de bitmaps
de símbolos y otros modos; JBG-02/JBG-12 siguen parciales.

JBG-12, refinamiento: T.88 §6.3.5 y §7.4.7.3 codifican dos pares de
coordenadas AT para la plantilla 0; la ruta de segmentos 40/42/43
intentaba consumir cuatro y rechazaba un flujo válido de 1×1. Un
contrato público RED lo reprodujo; ahora lee dos pares y acepta el
flujo bajo perfiles 1/2. El anexo F restringe el refinamiento a la
plantilla de 10 píxeles bajo perfiles 3/4/6. Se valida la plantilla en
regiones y en los procedimientos de refinamiento de texto/símbolos,
tanto con perfiles activos como tardíos. El contrato verifica rechazo
de plantilla 0 bajo 3/4/6 en flujo embebido, con perfil de página tardío
y con organización aleatoria; el caso de plantilla 1 existente pasa
bajo 3/4. El perfil 7 conserva su caso de símbolos refinados: su
prohibición de segmentos de región de refinamiento no elimina la
agregación refinada de símbolos que el propio anexo F limita a una
instancia. La matriz continúa parcial por falta de cobertura
diferencial/normativa de otras geometrías y combinaciones.

Validación del worktree posterior a ese cambio: `cargo test -p oxidize-pdf
--quiet` terminó con código 0; 6998 pruebas de biblioteca pasaron (3
ignoradas), los 111 contratos públicos JBIG2 pasaron y no hubo fallos en
las demás pruebas del paquete. Es evidencia de regresión/integración,
no de conformidad exhaustiva de las filas marcadas parciales.

JBG-05/JBG-12, refinamiento interno de texto: dos fixtures T.88 de
plantillas 0 y 1 de 12×12 se decodifican bajo perfil 1 y coinciden
píxel a píxel con las muestras independientes de Poppler registradas
en `provenance.json`. El perfil 3 rechaza la plantilla 0 con el error
específico de plantilla. La plantilla 1 de este corpus usa datos
numéricos Huffman, por lo que bajo perfil 3 llega al error numérico
esperado; no constituye un positivo de perfil 3. El contrato público
añadido eleva el total JBIG2 a 112. Sigue pendiente un fixture aritmético
de texto refinado con plantilla 1 para demostrar el positivo del perfil.

JBG-05, flags de texto: T.88 §7.4.3.1.1 obliga a poner
`SBRTEMPLATE=0` si `SBREFINE=0`. La ruta acotada aceptaba una página
válida de 6×6 tras cambiar solo ese bit a 1 en una región de texto
sin refinamiento. El contrato público falló en RED y pasa tras validar
los flags antes de decodificar. Los 113 contratos públicos JBIG2 pasan;
no implica cierre de JBG-05.

JBG-06, flags Huffman: un contrato público verifica tres restricciones
de T.88 §7.4.2.1.1 sobre un diccionario de exportación válido. La
combinación `SDHUFF=1`, `SDREFAGG=0`, `context used=1` ya se rechazaba,
pero después de buscar un contexto imposible; ahora se diagnostica el
flag inválido antes de esa búsqueda. También se prueban selector de
agregación sin agregación y selector `SDHUFFDH=2` reservado. Pasan 114
contratos públicos JBIG2; la fila sigue parcial.

API-04/CCF-06, feature opcional: una ejecución de biblioteca sin
features predeterminadas detectó que el contrato CCITT→Flate de #882
se ejecutaba aun cuando `compression` estaba deshabilitada y fallaba
con `FlateDecode requires the compression feature`. El test y otra
prueba Flate de filtros se compilan ahora solo con esa feature. La
compilación de tests sin features pasa sin advertencias; los 13
contratos `bounded_ccitt` disponibles allí y los 94 tests de filtros
con features predeterminadas pasan. Los otros ocho fallos de esa
ejecución completa sin features corresponden a pruebas ajenas a #882;
no se atribuye a este cambio un resultado verde de esa suite.

JBG-05/JBG-12, búsqueda del positivo aritmético bajo perfil 3:
el codificador de muestra de ITU 2018 acepta `-sym -Param -Template 1`
en la configuración TT6 y emite un diccionario aritmético de plantilla 1
con dos símbolos de 6×6. La copia temporal emitida tiene SHA-256
`72119aa8d0ced716de6aa44562bb8e4551dc4902f061993ee0e72e8d063dfa03`.
Al corregir la retención del diccionario, la referencia desde texto y
la terminación MQ del diccionario (`ff` → `ff ac`), Poppler acepta el
diccionario aislado. El texto TT6 aún produce `invalid width/height`.
Combinar el diccionario con el texto refinado del anexo H tampoco sirve:
Poppler informa siete bytes sobrantes y entrega una página en blanco.
Ambas combinaciones permanecen en `/tmp`, no se incorporan como fixtures
ni cuentan como prueba positiva. En esa fase faltaba un flujo íntegro
que Poppler decodificara sin errores y cuyo raster pudiera compararse
con la ruta acotada.

JBG-05/JBG-12, positivo aritmético bajo perfil 3: el tercer símbolo
exportado del diccionario local del anexo H mide 14×6; las primeras
sondas usaban símbolos distintos y alteraban los contextos del
refinamiento aritmético del texto. Se transcribieron los tres bitmaps
exportados del propio anexo H y se recodificaron como símbolos directos
con plantilla genérica 1 mediante el codificador de muestra T.88. El
generador reproducible completa el terminador MQ y la retención del
segmento; no copia bitmaps ni código del software de muestra. La página
y PDF nuevos pasan Poppler 24.02.0 sin diagnósticos, y el contrato público
`profile_three_decodes_arithmetic_template_one_refined_text` compara los
40 bytes de la página 37×8 con los píxeles de Poppler bajo perfil 3.
Ese contrato pasa; JBG-05/JBG-12 permanecen parciales por otras variantes
de texto y restricciones del anexo F.

JBG-05, texto transpuesto: sobre el mismo flujo aritmético se activa
`SBTTRANSPOSED` y se amplía la altura declarada de página y región de
8 a 37 filas para conservar las cuatro instancias. Poppler 24.02.0
extrae 185 bytes de raster de 37×37 sin diagnósticos; la ruta acotada
coincide byte a byte bajo perfil 3. La variante de 37×8 se descartó
porque Poppler informó `Invalid JBIG2 combine`; no se usó como
oráculo. El generador, los hashes y el PDF están en `provenance.json`.
Este caso cubre transposición con refinamiento aritmético, sin cerrar
las demás combinaciones de esquina, strips y operadores de JBG-05.

JBG-05, esquina de referencia: con `SBTTRANSPOSED=0`, cambiar
`SBREFCORNER` de 1 a 0 en el mismo texto 37×8 produce un raster
distinto. Poppler 24.02.0 lo extrae sin diagnósticos y la ruta acotada
coincide en los 40 bytes bajo perfil 3. El generador registra el PDF,
la página y el SHA-256 de las muestras. Las esquinas ensayadas sobre
la variante transpuesta produjeron el mismo raster, por lo que no se
registraron como evidencia de colocación distinta.

JBG-01, fronteras y forma larga: `random_access_payload_boundaries_and_all_prefixes_are_exact`
rechaza cada prefijo incompleto del archivo de acceso aleatorio y longitudes
declaradas un byte menores o mayores para sus dos cuerpos observables. La
suite de contratos públicos JBIG2 pasó 119/119 tras ese cambio y el
[ejemplo 1 de T.88 §7.2.8](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items)
se comprueba campo por campo; un archivo propio con siete referencias en
forma larga produjo en `jbig2dec` 0.20 un PBM P4 de 8×1 con byte `00`
(SHA-256 `52abb2219383ea55db6a31b2d7e63d935e80ed91384abade2b5269c811da2cbd`),
idéntico a la ruta pública. El generador y fixture tienen hashes en
`provenance.json`. Al ensayar cinco referencias, `jbig2dec` 0.20 falló:
su cálculo `(R+1)/8` descarta el byte de retención requerido por T.88
§7.2.4 para R=5/6 y también se queda corto para R=8–14. No se usa
ese decoder como oráculo de esas variantes. JBG-01 sigue en curso.

JBG-01, cierre de cabeceras y organización: `standalone_file_header_accepts_all_defined_flag_combinations`
recorre las 16 combinaciones de bits definidos de la cabecera del archivo;
las pruebas de EOF cubren ambos órdenes standalone y los errores por
asociación, cuerpo o datos posteriores. `long_form_retention_byte_boundaries_are_exact`
cubre recuentos 5/7/8/15/16/17 y sus bytes de retención, además de los
recuentos cortos, anchuras y el ejemplo 1 de T.88. La página 1 del corpus
de dos páginas, ya comparada con `jbig2dec`, conserva `0x40` en doce órdenes
físicos embebidos, seis con referencia global a un patrón. Una liberación
prematura del diccionario compartido falla en organización secuencial y
aleatoria; la retención diferida tiene su contrato separado. Las longitudes
indeterminadas MMR y aritméticas pasan en standalone secuencial y embebido;
los seis cortes antes de completar marcador y recuento fallan, y la frontera
exacta deja el segmento siguiente. `jbig2dec` 0.20 produce PBM P4 64×56
para ambos fixtures indeterminados; sus 448 bytes de raster son el inverso
bit a bit de las muestras PDF fijadas. SHA-256 de los PBM:
`ab2ac5ad36f24cd078eed0de1b3ccd9640430b2959aca96df25ced8ad81cd7b4`
(MMR) y `baa8dda5fa5ae1f93d0c89868f9f6a4e2ad2dc247f2fdedaafc289df4564e743`
(aritmético). La regresión de cierre pasa: 8 pruebas de cabecera, 59 del
decodificador acotado y 122 contratos públicos JBIG2. La discrepancia
limitada de `jbig2dec` con ciertos recuentos largos queda documentada y
las variantes se prueban estructuralmente contra T.88; JBG-01 queda
demostrado. JBG-02 es el siguiente criterio.
