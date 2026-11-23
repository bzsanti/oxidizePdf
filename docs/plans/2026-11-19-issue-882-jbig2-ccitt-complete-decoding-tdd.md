# Plan TDD — decodificación completa y acotada de JBIG2 y CCITT (#882)

Issue: #882 — Support bounded CCITT and JBIG2 stream decoding — https://github.com/bzsanti/oxidizePdf/issues/882

## Estado actual y relevo — 2026-11-22

Continuación 2026-11-23, JBG-01/JBG-02/JBG-11/JBG-14/reutilización: una
variante del archivo de dos páginas usa un único diccionario de patrones
MMR global (asociación 0), referido por regiones halftone de ambas páginas.
Las organizaciones secuencial y aleatoria producen los mismos dos PBM P4
que `jbig2dec` 0.20 (SHA-256
`4e9b421a782d7564df01e1f29635435771817b87b713b9466e859183fe19fcb3`).
`max_references=1` falla y 2 pasa; quitar la retención global después de
página 1 hace que la referencia de página 2 falle explícitamente. Los
archivos anteriores del generador se reproducen byte a byte. Quedan más
combinaciones de referencias y semántica PDF `JBIG2Globals` por cubrir.
Pasan 65 contratos públicos JBIG2, formato, Clippy con `-D warnings` y
`git diff --check`.

Continuación 2026-11-23, JBG-01/JBG-11/JBG-14: un generador propio crea el
mismo archivo JBIG2 de dos páginas en organización secuencial y de acceso
aleatorio. La página 1 tiene bitmap genérico MMR 2×1 `0x40`; la página 2,
3×2 `0xa0,0x40`. `jbig2dec` 0.20 produce el mismo PBM P4 concatenado en
ambas organizaciones (SHA-256
`4e9b421a782d7564df01e1f29635435771817b87b713b9466e859183fe19fcb3`).
El contrato público verifica orden, dimensiones, píxeles y límites
acumulados exactos Output 3, Pages 2 y Segments 7, con errores un paso por
debajo. La matriz sigue parcial por más organizaciones, relaciones y
variantes normativas. Pasan 64 contratos públicos JBIG2, formato, Clippy
con `-D warnings` y `git diff --check`.

Continuación 2026-11-23, JBG-07/dos planos MMR en grid 3×2: planos Group 4
con filas `101/010` y `001/000` reconstruyen índices Gray/XOR `[3,0,2]`
y `[0,3,0]`; solo el patrón 3 es negro. Poppler 24.02.0 y `jbig2dec`
0.20 coinciden en P4 `0x80,0x40`; la ruta pública devuelve esos bytes y
samples PDF `0x7f,0xbf`. Los hashes de strips, stream, PDF y oráculos están
en `provenance.json`. JBG-07 sigue parcial por skip, geometrías y otras
variantes de planos. Pasan 63 contratos públicos JBIG2, formato, Clippy con
`-D warnings` y `git diff --check`.

Continuación 2026-11-23, JBG-07/grid MMR 3×2: libtiff codifica dos filas
`101` y `010` en un strip Group 4, con patrones 1×1 blanco/negro. El stream
JBIG2 nuevo tiene SHA-256
`1f27b0428bca9ba5eee805b0f905b9208fa216b65f34deba9408c043b7f834bf`.
`qpdf --check` acepta el PDF; Poppler 24.02.0 y `jbig2dec` 0.20 coinciden
en raster P4 3×2 `0xa0,0x40`. El contrato público obtiene esos bytes y
samples PDF `0x5f,0xbf`, con límite de salida 1 rechazado y 2 aceptado.
Los cinco modos previos del generador conservan sus hashes de stream.
Pasan 62 contratos públicos JBIG2, formato, Clippy con `-D warnings` y
`git diff --check`. JBG-07 sigue parcial por geometrías y variantes restantes.

Continuación 2026-11-23, JBG-11/color de regiones binarias: la ruta de
página con capacidad de color rechazaba halftone, texto y refinamiento
inmediatos binarios pese a usar `REPLACE`. Se amplió la composición negra
con fondo transparente que ya funcionaba para regiones genéricas. Una prueba
RED/GREEN con halftone MMR 2×1 produce cobertura `[false,true]`; texto
Huffman 6×6 coincide con el raster Poppler de referencia tras invertir la
polaridad PDF; refinamiento auxiliar 1×1 conserva el píxel negro. El
generador reproduce el stream halftone coloreable (SHA-256
`b225f4f35c25bf03b461094d53563312d05f7783e6209ac671d8232f3404cbc9`),
`qpdf --check` pasa y Poppler 24.02.0 extrae samples `0xbf`. `jbig2dec`
0.20 rechaza la página con bit de color como NYI, por lo que no es oráculo
cromático aquí. Pasan 61 contratos públicos JBIG2 y 6971/6974 pruebas de
biblioteca (3 ignoradas), formato, Clippy con `-D warnings` y
`git diff --check`. Los mismos contratos comprueban además los pares de
tipo inmediato/lossless 22/23, 6/7 y 42/43 con máscaras idénticas. JBG-11
sigue parcial por operadores y variantes restantes. Para halftone tipo 22,
el generador crea otro PDF (SHA-256
`a7ed15891ebd42be7376f525767fb6ed1b2355222930aaba21771c979fb8e134`):
`qpdf --check` pasa y Poppler extrae PNG idéntico al tipo 23.

Continuación 2026-11-23, JBG-14/API-08: un contrato público confirma que
una página coloreada vacía 2×1 devuelve dos índices y dos marcas de cobertura,
con salida de diez bytes: `max_output_bytes=9` falla como `Output` y 10 pasa.
Pasan 58 contratos públicos JBIG2. Esta frontera comprueba el output de color
desde `decode_embedded`; faltan otras dimensiones y recursos para JBG-14.

Continuación 2026-11-23, CCF-06/Flate: un contrato público de tres filtros
verifica `Flate → ASCIIHex → CCITT` y `ASCIIHex → Flate → CCITT` con parámetros
CCITT en el índice 2 y límite de intermedio exacto/uno menos. El generador
PDF crea ambos órdenes; `qpdf --check` los acepta y Poppler 24.02.0 extrae
PNG 8×1 de un bit con scanline blanca `00 ff` en ambos, igual que la salida
acotada `0xff`. Los PDF anteriores del generador conservan sus hashes.
Pasan los 12 tests focales de filtros CCITT, formato, Clippy con
`-D warnings` y `git diff --check`. CCF-06 sigue parcial por los demás
filtros y órdenes.

Continuación 2026-11-23, JBG-14/página coloreada: `render` inicializaba un
vector de índices y otro de cobertura sin cobrar Work por esos recorridos.
Una prueba RED/GREEN para página vacía 2×1 fija 3 falla/4 pasa. Se reserva
dos unidades por píxel antes de crear ambos vectores. Pasan 60 pruebas
focales del decoder acotado y 57 contratos públicos JBIG2. JBG-14 continúa
parcial por otras rutas y límites.

Continuación 2026-11-23, JBG-14/sección de color T.45: una sección de 16
bytes con un run extendido de longitud cero cobraba solo tres unidades de
Work. La prueba RED/GREEN fija el costo de 16 bytes leídos más un ID
expandido: 16 falla y 17 pasa. Pasan las 3 pruebas focales de sección de
color, los 57 contratos públicos JBIG2 y 6969/6972 pruebas de biblioteca
(3 ignoradas). Pasan formato, Clippy con `-D warnings` y `git diff --check`.
JBG-14 sigue parcial por otros recorridos.

Continuación 2026-11-23, JBG-14/cabecera de paleta 54: leer los seis bytes de
dimensiones y cantidad no consumía Work. Una prueba falló en RED con límite 9
para una paleta de diez bytes y pasa tras cobrar esos seis bytes: 9 falla y 10
pasa. Las fronteras de paletas U16/U32 son ahora 12/13 y 18/19; la cadena
larga de flags tiene frontera 18/19. Pasan 5 pruebas focales de paleta y 57
contratos públicos JBIG2. JBG-14 permanece parcial.

Continuación 2026-11-23, JBG-14/paleta 54: la ruta cargaba Work por componente
RGB, pero decodificar `U16` y `U32` lee dos o cuatro bytes por componente.
Una prueba RED/GREEN inicial fijó límites 6/7 para 16 bits y 12/13 para 32
bits, incluido el byte de flags; la corrección posterior de la cabecera
desplazó estas fronteras. Se reserva el payload completo antes de
crear la paleta. Pasan 4 pruebas focales, 57 contratos públicos JBIG2 y
6967/6970 pruebas de biblioteca (3 ignoradas). JBG-14 sigue parcial por
otros recorridos. Pasan formato, Clippy con `-D warnings` y
`git diff --check`.

Continuación 2026-11-23, JBG-12/color de texto: el contrato público de
paleta 54 referida verifica ahora RGB con componentes de 8, 16 y 32 bits;
la ruta conserva respectivamente `U8`, `U16` y `U32` en `PagePixels::Color`.
Otro caso público rechaza `COLEXTFLAG=1` con operador externo OR, exigencia
de T.88 Amendment 3 §7.4.1.5. Pasan 57 contratos públicos JBIG2. La
composición de texto intermedio coloreado y un oráculo externo de color
siguen pendientes. Pasan formato, Clippy con `-D warnings` y
`git diff --check`.

Continuación 2026-11-23, JBG-07/grid MMR 2×2: el generador libtiff codifica
dos filas diferentes, `01` y `10`, y el mismo par de patrones 1×1 se coloca
en una página 2×2. `qpdf --check` pasa; Poppler 24.02.0 y `jbig2dec` 0.20
extraen P4 con raster `0x40,0x80`. El contrato público obtiene esos dos
bytes por `decode_embedded` y los samples PDF `0xbf,0x7f`. Pasan 57 contratos
JBIG2, formato, Clippy con `-D warnings` y `git diff --check`. El generador
reproduce byte a byte los fixtures previos. JBG-07 sigue parcial por
geometrías mayores y otras variantes.

Continuación 2026-11-23, JBG-07/tres planos MMR: el generador libtiff crea
ocho patrones 1×1, todos blancos salvo el índice 5, y tres planos codificados
`01,01,01`. La reconstrucción XOR selecciona índice 5 solo en la segunda
celda. `qpdf --check` acepta el PDF; Poppler 24.02.0 y `jbig2dec` 0.20
extraen P4 2×1 `0x40`, igual que `decode_embedded`. Pasan 56 contratos
públicos JBIG2. Continúan pendientes otras geometrías, índices y variantes
de planos MMR; la fila JBG-07 sigue parcial. Pasan formato, Clippy con
`-D warnings` y `git diff --check`; los fixtures previos se regeneran con
sus hashes intactos.

Continuación 2026-11-23, JBG-07/API-09: el decoder halftone MMR aceptaba
bytes posteriores al último plano y la ruta con un solo patrón aceptaba
datos pese a tener cero planos. T.88 §6.6.5 fija HBPP como
`ceil(log2(HNUMPATS))` y Annex C.5 decodifica exactamente HBPP planos.
Dos regresiones fallaron en RED y pasan al exigir que la ruta MMR o de cero
planos consuma todo el cuerpo. El contrato público también inserta un byte
tras el EOFB de un plano MMR válido y obtiene `InvalidData`. Pasan 13
pruebas del módulo, 55 contratos públicos JBIG2 y 6966/6969 pruebas de
biblioteca (3 ignoradas). La matriz de halftone sigue parcial.
También pasan formato, Clippy con `-D warnings` y `git diff --check`.
La suite completa del paquete pasó con código 0, incluidos integración y
documentación, tras esta validación de payload halftone.

Continuación 2026-11-23, JBG-07/dos planos MMR: el generador libtiff ahora
produce además un plano cero 2×1 y un bitmap colectivo 4×1 con patrones
blanco/blanco/blanco/negro. Un stream con dos planos consecutivos (alto `01`,
bajo codificado `00`) requiere XOR con el plano previo para obtener índice 3
en la segunda celda. Poppler 24.02.0 y `jbig2dec` 0.20 dan el mismo P4 2×1
`0x40`; el contrato público también obtiene `0x40` por `decode_embedded` y
samples PDF `0xbf`. Pasan 55 contratos públicos JBIG2. La matriz sigue
parcial por tres o más planos, otros índices, geometrías y límites. También
pasan formato, Clippy con `-D warnings` y `git diff --check`.

Continuación 2026-11-23, JBG-07/MMR de planos: un fixture original del proyecto
codifica con libtiff Group 4 la fila blanco/negro `0x40`, usada como bitmap
colectivo de dos patrones 1×1 y como un plano MMR de grid 2×1. El PDF generado
pasa `qpdf --check`; `pdfimages` de Poppler 24.02.0 y `jbig2dec` 0.20 producen
el mismo PBM P4 (`2×1`, raster `0x40`). El contrato público reproduce ese
píxel por `decode_embedded`, verifica polaridad PDF `0xbf` y el límite de
salida 0/1. Pasan 54 contratos públicos JBIG2. En ese estado faltaban planos
múltiples, XOR de planos y más geometrías; JBG-07 sigue parcial. Pasan también formato,
Clippy con `-D warnings` y `git diff --check`; el generador anterior conserva
sus hashes PDF y JBIG2 base.

Continuación 2026-11-23, JBG-14/diccionario de patrones: separar el bitmap
colectivo en patrones recorría todos sus píxeles sin cargar Work. La prueba
RED/GREEN `pattern_dictionary_charges_collective_bitmap_split_work` usa una
fila MMR blanca de 1×1: límite 10 falla y 11 pasa. La reserva se hace antes
de crear el vector de patrones. Pasaron las 11 pruebas del módulo, 53
contratos públicos JBIG2 y 6964/6967 pruebas de biblioteca (3 ignoradas).
La suite completa del paquete terminó con código 0, incluidos integración y
documentación. Formato, Clippy con `-D warnings` y `git diff --check` pasan.
JBG-14 permanece parcial por otros recorridos.

Continuación 2026-11-23, JBG-14/halftone: `decode_halftone` convierte el
número de celdas con comprobación de tamaño, omite los contextos MQ cuando
el diccionario tiene un solo patrón y carga trabajo por la máscara de skip,
el XOR de bytes de cada plano, la acumulación de índices y la composición
final. Dos pruebas RED/GREEN comprueban Allocation 518/519 para el caso sin
planos y Work 3/4 para una celda omitida. La frontera MMR de una celda pasa
a Work 38/39. Pasaron las 10 pruebas focales del módulo y los 53 contratos
públicos JBIG2, 6963/6966 pruebas de biblioteca (3 ignoradas), formato,
Clippy con `-D warnings` y `git diff --check`; JBG-14 y la matriz de
halftone siguen parciales.
Un intento anterior de la suite completa se interrumpió sin salida tras tres
minutos. La ejecución posterior sobre el estado actualizado terminó con
código 0; una prueba de integración tardó 155 segundos y pasó.

Continuación 2026-11-23, JBG-07/JBG-08: un subconjunto aislado de Annex H
contiene página, diccionario de patrones y región halftone lossless. El PDF
reproducible generado desde ese subconjunto pasa `qpdf --check`; Poppler
24.02.0 extrae con `pdfimages` un raster nativo 64×56 de 448 bytes, 568 bits
negros y SHA-256
`42444cb15d891b0574fffe070f08ae0ddf281a9c1d3c2ff5a764871f5fb06019`.
El nuevo contrato público compara esos píxeles con la ruta embebida, verifica
la polaridad PDF y los límites de salida 447/448. Pasaron 45 contratos JBIG2,
formato y `git diff --check`. La auditoría registra el
generador, hashes y alcance. Las filas siguen parciales por variantes sin
oráculo y procedencia/licencia del fixture sin acreditar.

El mismo subconjunto se contrastó como tipo inmediato 22 y con operadores
AND, XOR, XNOR, REPLACE y píxel inicial 1. Seis variantes coinciden byte a
byte con `pdfimages` de Poppler 24.02.0. La combinación AND/inicial 1
difiere: Poppler devuelve 840 bits negros y bounded 568. La cuadrícula 8×9
de patrones 4×4 cubre exactamente la región 32×36 sin solapamientos, por lo
que T.88 §6.6.5 exige que AND/inicial 1 iguale OR/inicial 0; el contrato
verifica esa igualdad. Dos desplazamientos del grid sin skip también coinciden
con Poppler; activar skip sobre el grid original produce 441 bits en Poppler
y 568 en bounded, aunque la máscara de omisión normativa está vacía. La
auditoría identifica ambas causas en el código fuente de Poppler 24.02.0:
el AND de mosaicos parciales de byte que terminan en el límite y la suma de
dimensiones sin escalar al calcular `HSKIP`. No se cambió el decoder para
copiar esas divergencias. `jbig2dec` 0.20 coincide con bounded para skip vacío
y tres desplazamientos con skip; sus raster quedaron congelados en otro
contrato. Para AND/inicial 1 devuelve 35 bits, distinto de Poppler y bounded;
la auditoría conserva la discrepancia. Pasaron 49 contratos públicos JBIG2,
formato y `git diff --check`. Falta tipo 20, más combinaciones de grid/skip y
otros patrones; JBG-07/08 continúan parciales.

JBG-08/plantillas: el selector aritmético 0–3 del diccionario de patrones
Annex H produce cuatro raster de 64×56 que coinciden byte a byte con Poppler
24.02.0 y `jbig2dec` 0.20. El generador y el contrato público incorporan
esas cuatro variantes; sus hashes están en la auditoría. Pasaron 50
contratos públicos JBIG2. Sigue pendiente una matriz de geometrías,
patrones distintos y un oráculo MMR independiente.

JBG-08/MMR: un generador C original del proyecto crea 16 patrones distintos
de 4×4 y los codifica como strip Group 4 mediante libtiff 4.5.1. Cada píxel
de los 16 patrones decodificados coincide con la fórmula fuente. El PDF
generado desde el MMR embebido pasa `qpdf --check`; Poppler y `jbig2dec`
coinciden en sus 448 bytes de raster (576 bits negros), igual que bounded.
Los hashes y comandos de reproducción figuran en la auditoría. Pasaron 51
contratos públicos JBIG2 y la prueba focal de biblioteca; siguen pendientes
otras geometrías, conteos y límites de JBG-08.

JBG-07/grid: el mismo stream de Annex H se contrastó con rotación y offsets
fraccionarios en cuatro variantes. Bounded coincide byte a byte con Poppler
y `jbig2dec` en tres; en una variante con origen X negativo coincide con
`jbig2dec` y difiere del raster de Poppler aunque ambos tienen 518 bits
negros. El contrato congela los hashes y la auditoría registra los campos
del grid y el conflicto. Pasaron 52 contratos públicos JBIG2. La causa de
la última divergencia se localizó en la rama de recorte `x < 0` de Poppler:
dos píxeles contiguos de un patrón situado en `x=-1` quedan intercambiados
porque no desplaza los bits tras descartar el origen negativo. Dos pruebas
de biblioteca verifican el recorte y el AND de mosaicos de medio byte;
ambas pasan. Otras combinaciones de vectores siguen pendientes.

JBG-07/tipo 20: un stream PDF reproducible con diccionario MMR, región
halftone intermedia y refinamiento inmediato 42 produce un píxel negro
`P4 0x80` en Poppler 24.02.0 y en la ruta bounded. La ruta PDF devuelve
`0x7f`, acepta límite 1 y rechaza 0; falta de referencia falla. El generador
`generate_jbig2_auxiliary_oracle.py --halftone` preserva los hashes y las
variantes anteriores del mismo generador quedaron idénticas. `jbig2dec`
0.20 no conserva la región tipo 20 como referencia de refinamiento, por lo
que este caso usa Poppler como oráculo externo. Un tipo 20 sin refinamiento
se rechaza por dejar un buffer auxiliar al cierre según T.88 §8.2, paso 6;
Poppler acepta ese stream aislado y su resultado blanco no se toma como
prueba de conformidad. Pasaron 53 contratos JBIG2.
La fila permanece parcial por la matriz de semitonos y otras variantes.

Antes del ajuste JBG-14/halftone, la suite completa del paquete (`cargo test
--offline --jobs 1 -p oxidize-pdf --features compression --quiet`) terminó
con código 0, incluidos tests de integración y documentación. Tras ese ajuste
se ejecutaron los 53 contratos públicos y la biblioteca; el cierre de #882
sigue condicionado a las filas parciales de la matriz y sus oráculos.

JBG-14: el cierre de páginas binarias carga ahora una unidad de trabajo por
fila cuando limpia el relleno de un ancho no divisible por ocho. La prueba
RED/GREEN de una página 1×2 exige límite 2 y rechaza límite 1; el caso
existente de refinamiento 1×1 pasó a frontera 58/59. Pasaron 58 tests JBIG2,
44 contratos públicos, 6958/6961 pruebas de biblioteca (3 ignoradas) y
formato, Clippy con `-D warnings` y `git diff --check`. La matriz sigue parcial.

JBG-14: el cierre de documentos carga ahora el trabajo de ordenar páginas
antes de hacerlo. Una prueba RED/GREEN de dos páginas verifica límite 1
rechazado y límite 2 aceptado en orden `[1, 2]`. El contrato público también
rechaza el viejo tipo 40 sin referencia. Pasaron 57 tests focales JBIG2,
44 contratos públicos, 6957/6960 pruebas de biblioteca (3 ignoradas) y
formato, Clippy con `-D warnings` y `git diff --check`. JBG-14 sigue parcial.

JBG-02/04/11: T.88 §7.3.1 exige que el tipo 40 tenga exactamente una
referencia intermedia; el validador ya no acepta cero. Esto reveló que un
fixture positivo anterior era inválido. El generador y las pruebas usan ahora
una cadena 36 → 40 → 42 válida, contrastada con Poppler (`P4`, 1×1, raster
`0x80`) y `qpdf --check`; pasaron 56 tests focales JBIG2 y 44 contratos
públicos, 6956/6959 pruebas de biblioteca (3 ignoradas), formato y Clippy
con `-D warnings`. `decode_file` rechaza archivos standalone sin página 1 según
T.88 §7.2.6; el stream embebido conserva su contrato separado. Las filas
JBG-02/04/11 siguen parciales.

CCF-04/modo mixto: una prueba adicional confirma que la resincronización
conserva el RTC de seis EOL más etiqueta 1 tras una fila dañada con `K=2` y
alineación por byte; un RTC truncado falla. Esta variante ya funcionaba con
la corrección anterior, pero no estaba cubierta por una prueba específica.

CCF-04/RTC: la resincronización tras una fila dañada y alineación por byte
acepta el primer EOL desalineado solo si comienza un RTC completo; antes
saltaba al segundo EOL y perdía el fin de bloque. La regresión falló en RED,
pasa ahora y rechaza un RTC truncado. Pasaron 41 tests focales CCITT,
6953/6956 pruebas de biblioteca (3 ignoradas), formato, Clippy con
`-D warnings` y `git diff --check`. Falta la matriz completa.

CCF-04: la recuperación de una fila Group 3 dañada con
`EncodedByteAlign=true` salta ahora los EOL cuyo bit final deja desalineada
la fila siguiente y busca uno alineado. Una regresión de tres filas verifica
la sustitución de la fila dañada y la decodificación posterior; pasaron los
40 tests focales CCITT, 6952/6955 pruebas de biblioteca (3 ignoradas),
formato y `git diff --check`. La cobertura CCF-04 sigue parcial.

Nueva evidencia normativa/diferencial: el ZIP público de ITU T.88 (08/2018)
incluye la especificación integrada y el corpus de conformidad. §8.2 respalda
el ciclo del buffer auxiliar, pero no define por separado el color tras un
refinamiento. TT2 falla en MMR tanto en bounded como en `jbig2dec` 0.20;
TT6 produce exportación negativa en bounded y desbordamiento de exportaciones
en `jbig2dec`; TT8 falla con exportación negativa en bounded y `jbig2dec`
rechaza su color. El software de muestra ITU decodifica IAEX sin usar esos
valores para exportar y su encoder escribe dos ceros IAEX en estas rutas.
Estos casos no autorizan relajar validaciones. PDF 1.7
§3.3.6 confirma que la ruta PDF debe omitir `End of Page`/`End of File` y
devolver monocromo. Detalles, hashes y fuentes en la auditoría.

JBG-04/color: una región genérica intermedia coloreada conserva ahora su
color de primer plano cuando un refinamiento inmediato consume el buffer
auxiliar. La prueba falló antes del cambio y pasa con stream embebido y
archivo standalone; faltan oráculo de color independiente, texto intermedio
coloreado y otras variantes. La propagación de color es una inferencia de la
semántica de buffers de T.88 §8.2 y de Amd. 3 §6.2.7.
Pasaron 6951/6954 pruebas de biblioteca (3 ignoradas), 44 contratos públicos
JBIG2, formato, Clippy con `-D warnings` y `git diff --check`.

JBG-11/color: páginas que permiten color admiten ahora regiones genéricas
binarias inmediatas con REPLACE. La prueba RED/GREEN comprueba negro sobre
transparencia y otra prueba mezcla rojo, azul y una capa binaria que cubre y
borra píxeles. La enmienda T.88 §7.4.8.5 aclara que el bit de página permite
color sin exigirlo en todas las regiones. Refinamiento, otros operadores y
otras variantes de regiones intermedias coloreadas siguen pendientes.
Pasaron 6950/6953 pruebas de biblioteca (3 ignoradas), 44 contratos públicos
JBIG2, formato, Clippy con `-D warnings` y `git diff --check`.

JBG-11: se corrigió el límite de la primera stripe según T.88 §7.4.8.6:
`y=max_stripe_size` es válido porque la norma mide desde la coordenada 0.
Una regresión falló antes del cambio y pasa para alturas conocida y
desconocida; `y=max+1` se rechaza. Falta la verificación completa de JBG-11.
Pasaron 6949/6952 pruebas de biblioteca (3 ignoradas), 44 contratos públicos
JBIG2, formato, Clippy con `-D warnings` y `git diff --check`.

Último avance CCF-03: el corpus independiente de libtiff incluye ahora 16
strips Group 4 adicionales con 12 filas y anchos de 1 a 127 píxeles. El
decoder coincide byte a byte con `Rows=12` y `Rows=0` usando EOFB. Pasaron
6948/6951 pruebas de biblioteca (3 ignoradas), formato, Clippy con
`-D warnings` y `git diff --check`; la matriz sigue parcial por variantes
T.6 pendientes. La norma
T.88 §7.4.9–10 permite que páginas striped de altura conocida no tengan un
último `End of Stripe`; no se añadió una restricción incorrecta en JBIG2.

**Objetivo:** cerrar la conformidad normativa y diferencial de #882. El
trabajo sigue incompleto y autorizado. Vibeduck revisión 33: los pasos
`ccitt-conformance` y `jbig2-conformance` están en curso;
`full-suite-closeout` sigue pendiente. El contrato enumera 21 criterios
sin cerrar completamente: CCF-01–06 y JBG-01–15; no representan 21 bugs
independientes. Ver `docs/reports/2026-11-19-issue-882-test-contract.md` y
`docs/reports/2026-11-19-issue-882-coverage-audit.md`.

Avance más reciente: el texto coloreado inmediato aplica los IDs T.45 a cada
instancia y conserva color y cobertura al componer la página. Pasaron pruebas
públicas con un símbolo de la paleta predeterminada y con una paleta 54
referida, incluida la ausencia de esa referencia, más la prueba interna de
dos colores con reemplazo de cobertura; 43 contratos públicos pasaron. Siguen pendientes vectores
independientes de texto coloreado, regiones intermedias y las demás filas
parciales de la matriz.
La tabla AMD3-3 de T.88 Amendment 3 se contrastó para los 32 IDs
predeterminados; pasan 6929/6932 pruebas de biblioteca (3 ignoradas). En el
ID 16 se adoptó el valor hexadecimal `#ffa500` frente a la cifra RGB
inconsistente de la tabla impresa.
Una prueba de tres regiones genéricas coloreadas inmediatas comprueba por la
ruta `decode_embedded` la paleta roja y azul, los índices de ambos píxeles y
el borrado transparente de solo uno al aplicar REPLACE.
Tras ajustar el ancho de la región de borrado a un píxel, pasaron 6930/6933
pruebas de biblioteca (3 ignoradas), formato, Clippy de biblioteca con
`-D warnings` y `git diff --check`.

CCITT: una regresión RED encontró que Group 3 mixto exigía EOL aun con
`EndOfLine=false`. PDF 1.7 §3.3.5 solo lo exige cuando el parámetro es
verdadero. La ruta acotada ahora acepta el marcador opcional en cualquier
modo; el vector de dos filas 1D/2D sin EOL pasa con `K=1`, `2` y `4` y por la
ruta pública de filtros. El mismo stream se rechaza con `EndOfLine=true`.
Group 4 también acepta EOL opcional y exige el marcador al activar el
parámetro. Pasaron 6933/6936 pruebas de biblioteca (3 ignoradas), formato,
Clippy de biblioteca con `-D warnings` y `git diff --check`.

El oráculo posterior ya cubre Group 3 mixto sin EOL: `pdfimages -png` de
Poppler 24.02.0 extrae `ff 00` de un PDF 8×2 generado con strip `cc4d45`,
igual que la ruta pública acotada; EOL explícitos dan el mismo resultado.
`EndOfLine=true` sin marcadores deja una segunda fila blanca en Poppler y
nuestra ruta lo rechaza. El generador reproducible y hash están en la
auditoría; las otras variantes CCF-02 permanecen parciales.
El generador ahora añade un caso sin EOL con `EncodedByteAlign=true`; Poppler
extrae igualmente `ff 00` y la ruta pública coincide. El decoder rechaza un
bit no nulo en el relleno entre filas. La matriz CCF-04 permanece parcial.
El mismo oráculo se amplió a Group 4: strips de dos filas con/sin EOL
opcionales coinciden con la extracción `ff 00` de Poppler y con el filtro
público; los hashes de ambos PDF están en la auditoría. CCF-03 permanece
parcial por las demás variantes T.6. Pasaron 6934/6937 pruebas de biblioteca
(3 ignoradas), formato, Clippy de biblioteca con `-D warnings` y
`git diff --check`.

JBIG2: una prueba pública colorea las cuatro instancias de texto de T.88
Annex H con IDs T.45 distintos, incluida una instancia refinada 5×8. Los
índices se cotejan con las posiciones x=0, 8, 16 y 23 de Annex H; la
cobertura 37×8 coincide con la extracción Poppler tras invertir la polaridad
PDF. No hay aún un decodificador externo de la extensión cromática para una
comparación diferencial completa. Pasaron 44 contratos públicos JBIG2,
formato, Clippy del contrato con `-D warnings` y `git diff --check`.

CCITT: 64 strips de libtiff 4.5.1 verifican doce filas de Group 3 1D y
mixto 2D para 16 anchos entre 1 y 127 píxeles, con y sin fill bits. Un caso
RED de un píxel reveló que la alineación saltaba ceros del EOL siguiente;
la ruta ahora conserva ese marcador. El corpus pasa con `EndOfLine`
verdadero/falso, `Rows=12`/`Rows=0` hasta EOD, `EncodedByteAlign` y, en
mixto, `K=1`, `2` y `4`;
generador y datos quedan en `tests/fixtures/issue882`. Pasan 37 tests
focales CCITT, 6936/6939 pruebas de biblioteca (3 ignoradas), formato,
Clippy de biblioteca y pruebas con `-D warnings` y `git diff --check`.
CCF-01/02/04
siguen parciales por las variantes no representadas en el corpus.

JBG-13: se retiró un enmascarado del relleno PDF tras contrastarlo con el
contrato público de refinamiento auxiliar: una imagen de un píxel negro
devuelve `0x7f`, donde solo el bit alto es visible. La prueba y el oráculo
Poppler no justifican cambiar los siete bits sobrantes. JBG-13 sigue parcial.

JBG-14: una prueba RED mostró que el dibujo de texto coloreado no cobraba
el recorrido de píxeles visibles. La reserva de Work incluye ahora búsqueda
de paleta y área recortada antes de cambiar la salida. Un símbolo 10×10 falla
con 100 y pasa con 101; al recortarlo a 5×5 falla con 25 y pasa con 26.
Pasaron 6938/6941 pruebas de biblioteca (3 ignoradas), formato y Clippy
con `-D warnings`; JBG-14 sigue parcial por los demás recorridos.
La composición de regiones directas también cobra ahora Work por el área
visible antes de dibujar: 10×10 falla/pasa en 99/100 y 5×5 recortado en
24/25. Pasaron 6938/6941 pruebas de biblioteca (3 ignoradas), 44 contratos
públicos JBIG2 y 44 pruebas focales; el resto de JBG-14 permanece pendiente.
`PageBuffer` ahora reserva Work también al copiar los píxeles durante
`grow_checked` y `trim_checked`: las fronteras 5/6 y 3/4 pasan. Pasaron
6939/6942 pruebas de biblioteca (3 ignoradas) y los 44 contratos JBIG2;
JBG-14 sigue parcial.
El refinamiento de regiones reserva ahora Work para copiar el bitmap de
referencia, tanto desde la página como desde una región intermedia. El
fixture auxiliar 1×1 requiere dos unidades más: 19 falla y 20 pasa. JBG-14
sigue parcial por los recorridos no auditados. Pasaron 6940/6943 pruebas de
biblioteca (3 ignoradas), 44 contratos públicos JBIG2, formato y Clippy con
`-D warnings`. Esas fronteras preceden los cargos de encabezado y cierre de
página documentados abajo.

JBG-14: el parser de encabezados acotado cobra ahora los bytes reales de
`Vec<bool>` y `Vec<u32>`, incluidos sus dos márgenes de reserva, y el trabajo
de recorrer referencias y flags de retención. Una prueba RED/GREEN fija las
fronteras de la forma corta (Allocation 261/262; Work 2/3) y larga
(281/282; 10/11). Los contratos de Work acumulado se actualizaron según los
encabezados de cada fixture: 23/24 para refinamiento auxiliar, 458/459 para
texto refinado y 134 para dos regiones repetidas antes del tercer rechazo.
Pasaron 6941/6944 pruebas de biblioteca (3 ignoradas) y 44 contratos
públicos JBIG2. Esas dos primeras fronteras preceden el cargo del recorrido
de metadata al cerrar la página. JBG-14 sigue parcial por otras reservas y
recorridos.

JBG-14: el cierre de página cobra Work por revisar la metadata de segmentos
en busca de buffers auxiliares sin consumir. Una prueba RED/GREEN falla con
2 y pasa con 3 entradas; en los fixtures acumulativos la frontera de
refinamiento auxiliar pasa a 26/27 y la de texto refinado a 462/463.
Pasaron 6943/6946 pruebas de biblioteca (3 ignoradas). Quedan otros
recorridos y reservas por auditar.

JBG-14: aplicar los flags de retención vuelve a recorrer las referencias
después del parseo. Ahora cobra Work por cada referencia y por el flag del
segmento actual antes de mutar el almacén. La prueba aislada falla con 3 y
pasa con 4 unidades para tres referencias; las fronteras acumuladas son
30/31 para refinamiento auxiliar y 467/468 para texto refinado. La tercera
región repetida se rechaza con límite 137 tras aceptar las dos primeras.
Pasaron 6944/6947 pruebas de biblioteca (3 ignoradas). JBG-14 sigue parcial.
Pasaron también los 44 contratos públicos JBIG2, `cargo fmt --all --check`,
Clippy de biblioteca y pruebas con `-D warnings`, y `git diff --check`.

JBG-14: la validación de referencias segmentales ahora cobra las pasadas de
asociación de página, tipo permitido y marcado de buffer auxiliar antes de
mutar metadata. Dos referencias de diccionario fallan/pasan con Work 5/6;
una extensión con dos referencias falla/pasa en 1/2 porque solo recorre la
asociación de página. Las comprobaciones previas de existencia y orden de
referencias cobran también una pasada en las organizaciones embebida,
secuencial y de acceso aleatorio; esta última comprueba tanto el índice de
cabeceras como la disponibilidad al procesar cuerpos. Los fixtures
acumulativos fallan/pasan en 34/35 y 471/472. Pasaron 6945/6948 pruebas de
biblioteca (3 ignoradas); JBG-14 y el resto de la matriz siguen parciales.

CCF-05: una prueba RED encontró que `Rows=100` con EOD después de una fila
reservaba memoria para las cien filas declaradas. La salida ahora crece según
las filas decodificadas y ajusta su crecimiento geométrico al presupuesto de
Allocation: una fila T.4 falla/pasa en 88/89 bytes totales de scratch y
salida; tres filas T.6 fallan/pasan en 90/91. Pasaron 6946/6949 pruebas de
biblioteca (3 ignoradas). CCF-05 continúa parcial por los otros límites y
combinaciones del contrato.

CCF-04: con `EncodedByteAlign=true`, la ruta exige que los códigos de fila
empiecen en un límite de byte después de un EOL obligatorio u opcional. La
prueba RED aceptaba el segundo código en el bit 39; tras el cambio pasa el
control en el bit 40 y se rechaza el caso desalineado, también por la ruta
pública de filtros. El fixture sintético de recuperación se alineó de acuerdo
con su parámetro. Poppler 24.02.0 extrae la misma imagen de ambos PDF de
prueba, así que no es oráculo negativo; generador y hashes constan en la
auditoría. CCF-04 sigue parcial.

CCF-06: la ruta pública acotada pasa dos órdenes de tres filtros,
`ASCIIHexDecode → RunLengthDecode → CCITTFaxDecode` y
`RunLengthDecode → ASCIIHexDecode → CCITTFaxDecode`. Ambos strips blancos de
8 píxeles producen `0xff` con parámetros CCITT en el índice 2 y fallan si se
mueven al índice 1. El mayor intermedio mide tres bytes: límite 2 falla,
límite 3 pasa. Pasaron 6942/6945 pruebas de biblioteca (3 ignoradas);
la matriz sigue parcial por los demás órdenes y filtros.
Los dos PDF reproducibles pasan `qpdf --check` y Poppler 24.02.0 extrae
scanlines PNG `00 ff` de 8×1. Hashes y procedimiento constan en la
auditoría; los PDF previos del generador conservan sus hashes.

Avance de esta sesión: el bit 7 de Page information ahora devuelve
transparencia para una página sin regiones, aunque el píxel predeterminado
sea negro. El presupuesto cuenta 5 bytes por píxel de salida en páginas de
color conocidas y striped; el adaptador PDF rechaza la salida de color.
En ese primer incremento, las regiones compuestas en una página de color se
rechazaban explícitamente hasta implementar cobertura y paleta.
La prueba RED produjo `e0 e0` en vez de cobertura transparente. Tras el
cambio pasaron 120 pruebas JBIG2, 41 contratos públicos, 6921 pruebas de
biblioteca (3 ignoradas), formato, Clippy y `git diff --check`. El siguiente
trabajo es composición de regiones de color y corpus diferencial de las
filas parciales de la matriz.

Avance posterior: las regiones genéricas coloreadas inmediatas 38/39 ya
resuelven IDs del conjunto predeterminado o de paletas 54 referidas y
componen REPLACE con fondo transparente. Pasan un caso MMR rojo de 2×1,
una paleta referida, un reemplazo que borra cobertura y rechazos para
capacidad de página/archivo ausente, operador inválido e ID sin paleta.
Después de la prueba negativa de ID y del cargo de la tabla de capas,
pasaron 122 pruebas JBIG2, 41 contratos públicos, 6923 pruebas de biblioteca
(3 ignoradas), formato, Clippy y `git diff --check`. JBG-11/12 siguen parciales: faltan regiones
intermedias y de texto coloreadas, IDs T.45 y oráculo diferencial de color.
La regresión adicional de longitud indeterminada coloreada pasó: sin longitud
explícita no hay frontera fiable para el ID final de primer plano.

Siguiente incremento de color: el parser acotado separa la sección final de
texto y decodifica sus IDs T.45 con NCOMP=1, COMPLEN=1, NVALS igual a instancias,
runs cortos/largos, fronteras exactas y presupuesto de memoria/trabajo. Dos
pruebas normativas del parser y la matriz de referencias pasan; las regiones
de texto coloreadas todavía devuelven error explícito antes de renderizar.
T.88 original §7.4.3.1.1 codifica SBCOMBOP en dos bits para cuatro operadores,
mientras Amendment 3 §6.4.2 prescribe REPLACE para texto coloreado sin añadir
un quinto código a ese campo. La integración necesita un vector normativo de
texto coloreado o aclaración de la edición consolidada antes de fijar la
interpretación de esos bits. Fuente: T.88 (2000)/Amd.3 y T.45 §2.1.
Tras este incremento pasaron 6926 pruebas de biblioteca (3 ignoradas),
41 contratos JBIG2, formato, Clippy y `git diff --check`. Una prueba de
segmento público demuestra que NVALS incorrecto se rechaza y que la ruta
válida llega al error explícito de composición pendiente.

Última evidencia: la ruta pública de CCITT recupera un strip T.4 dañado con
`DamagedRowsBeforeError=1` y rechaza el mismo strip con límite 0 o un límite
de salida insuficiente. El control válido coincide con Poppler; el caso dañado
no, y Poppler da el mismo bitmap para ambos límites de recuperación. Un
generador reproducible conserva las tres variantes. libtiff 4.5.1 generó y
verificó un corpus Group 3 1D de 167 filas con carreras de terminación
0–63 y makeup en múltiplos de 64 hasta 2560, con complementos negros; el
decoder acotado coincide para ambas polaridades.
Pasaron 79 pruebas CCITT, 6916/6919 pruebas de biblioteca (3 ignoradas),
formato, Clippy de biblioteca y `git diff --check`. CCF-01/04 siguen parciales;
la matriz e informe contienen los detalles y checksums.

JBG-11: se corrigió el rechazo del bit 5 válido de `Page information`.
Una página sin regiones auxiliares ahora admite esa capacidad, mientras una
región intermedia exige que el bit esté activo. La prueba falló en RED y pasa
en GREEN; pasaron 116 pruebas JBIG2, 6917/6920 de biblioteca (3 ignoradas),
formato, Clippy y `git diff --check`. Siguen pendientes la composición
auxiliar completa y la extensión de color.
Un segundo RED mostró que una región intermedia MMR sin refinamiento salía
como página válida aunque dejaba un buffer auxiliar pendiente. La ruta
standalone con `End of page` y la ruta PDF embebida ahora rechazan ese caso.
Pasaron 117 pruebas JBIG2, 6918/6921 de biblioteca (3 ignoradas), formato,
Clippy y `git diff --check`. JBG-11 sigue parcial por las demás combinaciones.
Los 40 contratos JBIG2 pasan después de corregir a `0x26` el flag de página
de un fixture que sí contiene una región intermedia; `0x06` omitía el permiso
para el buffer auxiliar exigido por T.88 §7.4.8.5.
Un PDF mínimo reproducible con los segmentos 48→40→42 produce el píxel
negro `0x80` en Poppler 24.02.0. El stream congelado produce `0x7f` por
`decode_stream_with_limit`, con polaridad PDF y límite exacto de un byte;
los 41 contratos JBIG2 pasan. Ver checksums en la matriz.
Una variante con región genérica MMR intermedia 36→42 también coincide con
Poppler (`0x80` en PBM) y con la ruta pública (`0x7f` en polaridad PDF);
el mismo contrato verifica ambas cadenas.

- Estado Git: `develop` en `ad3685d91e4ff180323a3ef7313d655bb39fb222`;
  1586 rutas `.log` borradas por petición expresa del usuario, 15 rutas
  modificadas y ninguna sin seguimiento en el relevo inicial. Ahora hay 20
  rutas modificadas y 44 sin seguimiento, principalmente fixtures nuevos de
  #882. No se hizo stage, commit, push ni
  cambio de rama. Además de #882 hay cambios documentales de otros issues;
  conservarlos y no atribuir autoría individual sin comprobarla.
- CCITT: están implementadas y probadas correcciones de EOFB T.6 exacto,
  relleno `EncodedByteAlign`, EOD con `Rows` conocido o desconocido y
  `EndOfBlock=false`, y presupuesto de memoria cuando EOB prevalece sobre
  `Rows`. Se corrigió también `EncodedByteAlign` entre filas cuando `Rows=0`
  y `EndOfBlock=false`: la regresión falló antes y pasa después, incluidos
  los rechazos de relleno no nulo y filas sin alinear. La extensión sin
  compresión T.4/T.6 funciona en la ruta 2D cuando
  sale del modo dentro de la misma fila; se rechazan selectores reservados.
  La entrada desde 1D funciona cuando sale del modo en la misma fila. En
  Group 4, los patrones y los códigos de salida pueden cruzar filas con estado
  conservado; el código de salida sin píxeles al terminar una fila se consume
  antes de empezar la siguiente. En Group 3, T.4 exige EOL al cerrar cada fila:
  los códigos que emiten píxeles más allá del límite se rechazan, pero el código
  de salida sin píxeles tras completar la fila se acepta. El color inicial de
  cada fila se reinicia. Hay oráculo diferencial para patrones dentro de fila;
  el cruce T.6 aún carece de uno que lo admita.
  Una prueba diferencial adicional compara 12 filas por cada uno de 11 anchos
  (1–64) con el codificador y decodificador `fax`, ambas polaridades de
  `BlackIs1` y relleno de filas no alineadas. Pasa; la extensión que cruza
  filas sigue sin oráculo independiente.
  Un strip T.6 de cinco píxeles generado por `fax` y envuelto en
  `ASCIIHexDecode` valida en la ruta pública el índice de `DecodeParms`,
  ambas polaridades `BlackIs1` y el relleno a cero de una fila no alineada.
  libtiff 4.5.1 aceptó un TIFF T.6 de control, pero informó
  `Uncompressed data (not supported)` para el cruce con `T6Options=2`;
  [OxideAV](https://github.com/OxideAV/oxideav-tiff/blob/master/src/ccitt.rs)
  limita sus patrones sin compresión al ancho de la fila. Ninguno valida ese
  cruce como oráculo positivo.
- JBIG2: `F01_200_TT9/TT10` coinciden byte a byte con sus BMP y con
  `jbig2dec` 0.20 al añadir EOF a copias temporales. `TT1` sigue con oráculos
  contradictorios; `TT2` también falla en `jbig2dec` y no justifica un
  cambio especulativo. `TT3` y otros export runs fallan en IAEX con valores
  negativos; `jbig2dec` también informa exportación fuera de rango, pero
  difiere del bitmap de referencia. El software de muestra no aplica los
  valores IAEX que lee, así que su BMP no valida esas exportaciones. El
  fixture embebido Annex H sí tiene coincidencia de píxeles con `jbig2dec`;
  una prueba nueva confirma que las exportaciones alternas conservan el bitmap
  y el orden de cada símbolo seleccionado. Esa prueba cubre el selector, no
  valida IAEX ni resuelve los vectores contradictorios. Dos fixtures Huffman
  adicionales importan tres símbolos de Annex H y seleccionan el primero o
  el segundo mediante runs B.1. La ruta pública reproduce dos imágenes
  distintas obtenidas con Poppler 24.02.0. Otros dos fixtures exportan ambos
  símbolos; los IDs de texto 0 y 1 reproducen sus imágenes respectivas, lo
  que verifica el orden Huffman de extremo a extremo. Tres fixtures positivos
  IAEX usan símbolos importados y runs `[0,2,1]`/`[1,2]` codificados por el
  encoder MQ de ITU 2018, calibrado contra H.2; la ruta pública coincide con
  Poppler y con las imágenes Huffman equivalentes para los primeros dos.
  Otros dos fixtures crean símbolos aritméticos nuevos de 1×1, negro y blanco,
  y los exportan en orden con IAEX `[0,2]`; la ruta pública coincide con
  Poppler. Dos fixtures adicionales prueban clases de altura consecutivas
  (1×1 y 1×2) y muestran el píxel negro de la segunda clase en la fila
  siguiente; Poppler y la ruta pública coinciden. Faltan más variantes de
  altura, refinamiento/aggregación y resolver los oráculos contradictorios
  antes de alterar la ruta estricta.
  En composición de página se corrigió el cast de `x/y` `u32` a `i32`:
  `u32::MAX` ya no aparece en el borde opuesto. La regresión falló antes del
  cambio y pasa después; también pasa con una región genérica MMR inmediata
  por `decode_embedded`. JBG-11/JBG-14 siguen parciales.
  La ruta estricta también comprueba el bit de página que permite regiones de
  refinamiento: los tipos 40/42/43 se rechazan cuando está desactivado. La
  regresión falló antes y pasa después; el fixture válido activa el bit y los
  35 contratos JBIG2 pasan. JBG-04/JBG-11 siguen parciales.
  Sin override del operador de página, la ruta estricta comprueba ahora que
  las regiones directas declaren el operador predeterminado. Una región MMR
  `REPLACE` frente a página `OR` falló en RED y ahora se rechaza; la variante
  que declara `OR` se decodifica. JBG-11 sigue parcial.
  Una tabla de 18 combinaciones comprueba por `decode_embedded` los cinco
  operadores de región con fondo blanco y negro, con override o con los cuatro
  operadores predeterminados de página. Incluye los píxeles no cubiertos por
  la región y compara bits visibles, pues el padding no es parte de la imagen.
  Otro vector público compone tres regiones MMR inmediatas: `REPLACE`, `XOR`
  solapado y `OR` recortado en el borde derecho; da `[0x40, 0]` en 2×2.
  En páginas de altura desconocida, las regiones de una stripe posterior
  preparan ahora el crecimiento antes de componerse. La prueba de una región
  en la segunda stripe falló en RED al perder el píxel y pasa después. La
  reserva de salida por altura evita cobrarlo dos veces en `End of Stripe`:
  cuatro bytes exactos pasan y un límite de tres falla por `Output`.
  También se validan los dos límites temporales de T.88 §7.4.10: una región
  posterior no puede tocar filas cerradas y una región anterior no puede
  alcanzar filas bajo el siguiente marcador. Dos casos fallaron en RED y ahora
  se rechazan con errores específicos; la región válida de la segunda stripe
  sigue pasando.
  T.88 §7.4.9 exige que `End of Page` cierre los segmentos asociados a la
  página. Una extensión opcional asociada tras ese marcador se aceptaba como
  imagen válida; la regresión falló en RED y ahora se rechaza al procesar el segmento.
  En standalone secuencial y random-access se exige ahora orden creciente de
  números de segmento, con huecos permitidos. Ambos casos descendentes
  fallaron en RED; un stream embebido fuera de orden sigue siendo válido.
  La validación de `End of Page` se movió al pase de datos para cubrir también
  random-access; su extensión posterior se aceptaba en RED y ahora se rechaza.
  Los fixtures standalone con `End of Page` numerado después de `End of File`
  y los perfiles positivos con números descendentes se renumeraron para que
  sigan probando casos normativamente válidos.
  En streams embebidos, una región inmediata número 2 que refiere a la región
  intermedia número 1, almacenada físicamente después, fallaba en RED. Ahora
  los cuerpos se leen en orden físico y se procesan por número de segmento;
  se carga al presupuesto el trabajo de ordenarlos. La regresión produce el
  píxel esperado y los 38 contratos JBIG2 pasan. JBG-01 sigue parcial.
  En la ruta PDF acotada, ISO 32000-1 §7.4.7 prohíbe `End of Page` y
  `End of File` y separa los segmentos globales en `JBIG2Globals`. Una página
  válida sin `End of Page` falló en RED. La finalización al acabar el stream
  funciona ahora, incluida una página de altura desconocida con `End of
  Stripe`; los marcadores y los globales fuera de su stream se rechazan.
  Annex H sin el marcador final coincide byte a byte en la ruta PDF acotada
  con `annex-h-samples.bin` y respeta el límite exacto de salida.
  JBG-13 sigue parcial por falta de corpus PDF diferencial amplio.
  Un refinamiento inmediato sin referencia intermedia debe componerse con
  `REPLACE` aunque la página no permita override de operadores. Un píxel
  blanco sobre fondo negro falló en RED y ahora queda blanco. En una stripe
  posterior de página de altura desconocida, las filas no materializadas de
  la referencia deben usar el fondo de página: el caso TPGRON falló en RED
  con `[0x80, 0]` y ahora produce `[0x80, 0x80]`. JBG-04/JBG-11 siguen
  parciales por cobertura normativa y diferencial incompleta.
  No incorporar corpus externo sin licencia comprobada.
- Validación más reciente: `cargo test --offline --jobs 1 -p oxidize-pdf
  --features compression --quiet` terminó con código 0 tras el nuevo caso:
  biblioteca 6875 éxitos, 0 fallos y 3 ignoradas; integración y doctests
  también pasaron. `cargo fmt --all -- --check` y `git diff --check` pasaron.
  `cargo clippy --offline --jobs 1 -p oxidize-pdf --features compression
  --lib -- -D warnings` pasó antes de añadir este test y no se repitió.
  Tras la prueba diferencial nueva, la biblioteca terminó con 6876 éxitos,
  0 fallos y 3 ignoradas; también pasaron sus 21 casos CCITT focales,
  `cargo fmt --all -- --check` y `git diff --check`. La suite de integración
  completa precedente es anterior a ese último test.
  El generador `generate_reference.py` ahora conserva los segmentos de fin de
  página en los streams `.jb2` al regenerar; los fixtures anteriores quedaron
  byte a byte iguales a los versionados. Los 31 contratos de integración
  `issue_882_jbig2_contracts` pasaron tras los dos casos de exportación de un
  símbolo; 32/32 pasan tras los dos casos nuevos de exportación múltiple
  Huffman. Tras añadir tres variantes IAEX aritméticas pasaron los 33/33
  contratos, `cargo fmt --all -- --check` y `git diff --check`.
  Con los dos símbolos aritméticos nuevos, pasaron 34/34 contratos JBIG2,
  `cargo fmt --all -- --check` y `git diff --check`.
  Tras los casos de clases de altura pasaron 35/35 contratos JBIG2,
  `cargo fmt --all -- --check` y `git diff --check`.
  Tras la prueba de cadena CCITT, la biblioteca completa pasó 6877 pruebas,
  con 0 fallos y 3 ignoradas; formato y `git diff --check` también pasaron.
  Tras la corrección de coordenadas pasaron las dos regresiones focales, la
  biblioteca completa (6879 éxitos, 0 fallos, 3 ignoradas), los 35 contratos
  JBIG2, `cargo fmt --all -- --check`, `git diff --check` y Clippy de biblioteca
  con `-D warnings`.
  Tras corregir la alineación con `Rows=0`, la biblioteca completa pasó con
  6880 éxitos, 0 fallos y 3 ignoradas; también pasaron formato,
  `git diff --check` y Clippy de biblioteca con `-D warnings`.
  Tras validar el bit de refinamientos de página, la biblioteca completa pasó
  con 6881 éxitos, 0 fallos y 3 ignoradas; pasaron los 35 contratos JBIG2,
  formato, `git diff --check` y Clippy de biblioteca con `-D warnings`.
  Tras validar también el operador de regiones directas, la biblioteca
  completa pasó con 6882 éxitos, 0 fallos y 3 ignoradas; pasaron los 35
  contratos JBIG2, formato, `git diff --check` y Clippy de biblioteca con
  `-D warnings`.
  La tabla de 18 combinaciones de operadores pasó en su prueba focal; formato
  y `git diff --check` pasaron. La suite completa precedente es anterior a
  esta ampliación de pruebas, que no cambió el código de producción.
  La prueba focal de tres regiones solapadas y recortadas pasó; todavía no se
  repitió la suite completa tras añadirla.
  Tras la corrección de crecimiento anticipado de stripes pasaron 6885
  pruebas de biblioteca, 0 fallos y 3 ignoradas, los 35 contratos JBIG2,
  formato, `git diff --check` y Clippy de biblioteca con `-D warnings`.
  Tras validar ambos límites temporales de `End of Stripe` pasaron 6886
  pruebas de biblioteca, 0 fallos y 3 ignoradas, los 35 contratos JBIG2,
  formato, `git diff --check` y Clippy de biblioteca con `-D warnings`.
  Tras exigir `End of Page` como último segmento asociado pasaron 6887
  pruebas de biblioteca, 0 fallos y 3 ignoradas, los 35 contratos JBIG2,
  formato, `git diff --check` y Clippy de biblioteca con `-D warnings`.
  Tras validar el orden standalone pasaron 6887 pruebas de biblioteca, 0
  fallos y 3 ignoradas, los 38 contratos JBIG2, formato, `git diff --check`
  y Clippy de biblioteca con `-D warnings`.
  Tras procesar el orden lógico embebido y cargar el coste de ordenación,
  pasaron 6887 pruebas de biblioteca, 0 fallos y 3 ignoradas, los 38 contratos
  JBIG2, formato, `git diff --check` y Clippy de biblioteca con `-D warnings`.
  Tras la corrección de la ruta PDF, `cargo test --offline --jobs 1 -p
  oxidize-pdf --features compression --quiet` terminó con código 0: la
  biblioteca pasó 6890 pruebas, 0 fallos y 3 ignoradas; los 39 contratos
  JBIG2 pasaron, incluidos los bytes de Annex H sin `End of Page`. También
  pasaron Clippy de biblioteca con `-D warnings` y `git diff --check`.
  Tras corregir la composición de refinamientos y el fondo de referencia en
  stripes posteriores, pasaron 6890 pruebas de biblioteca, 0 fallos y 3
  ignoradas, los 39 contratos JBIG2, formato, `git diff --check` y Clippy de
  biblioteca con `-D warnings`. La suite global anterior es previa a estas
  dos correcciones; no se le atribuye cobertura posterior.

**Siguiente acción:** ampliar el corpus diferencial de la extensión T.4/T.6
y resolver la falta de oráculo independiente para el cruce T.6: OxiArc y
Poppler rechazan ese caso, libtiff no implementa la extensión y OxideAV
limita el segmento a una fila, aunque T.6 §2.3.1 permite el cruce. Mantener CCF-02/03
parciales hasta cubrir la matriz con vectores normativos y diferenciales.
Después retomar las filas JBG parciales
sin alterar `TT1/TT2/TT3` a partir de oráculos contradictorios. Ejecutar
`cargo test --offline --jobs 1 -p oxidize-pdf --features compression --lib
--quiet` y las pruebas de contratos/diferencial pertinentes tras cambios;
reservar el cierre de suite completa para cuando la matriz deje de tener
filas pendientes.

**Cierre y temporales:** no quedaron procesos de `cargo test`, `cargo run`,
`jbig2dec` ni `pdftoppm` activos. Inspección limitada a rutas
`/tmp/issue882-*`, `/tmp/jbig2dec-master` y
`/tmp/oxidize-merged-remote-branch-candidates.txt`: 7199 archivos,
7 689 121 133 bytes; corte 2026-11-16 22:27:17 UTC. Los 198 archivos
con mtime anterior al corte (4 405 577 bytes) son corpus/fuentes extraídos
que aún sirven de evidencia o herramienta; se preservaron. Los demás son
más recientes de cinco días y también se preservaron. Candidatos elegibles
para borrar: 0; borrados: 0; bytes recuperados: 0. `cargo-sweep-sweep 0.8.0`:
`cargo sweep --dry-run --time 5 /home/santi/repos/BelowZero/oxidizePdf/oxidize-pdf`
y `cargo sweep --time 5 /home/santi/repos/BelowZero/oxidizePdf/oxidize-pdf`
terminaron sin limpiar nada del `target` del workspace. No se inspeccionaron
cachés compartidas ni el resto de `/tmp`.

La auditoría de material sobrante ya fue atendida: los 1586 logs versionados
se retiraron conforme a la decisión del usuario; la auditoría de ramas solo
identificó candidatas fusionadas, sin borrarlas. Los manifiestos históricos
siguen siendo snapshots de su fecha. Las secciones siguientes conservan la
evidencia de la investigación; sus estados y próximas acciones anteriores
son históricos y quedan sustituidos por este resumen.
Se retiraron del encabezado anterior la petición ya resuelta de auditar
material sobrante y las acciones siguientes vencidas; se conservaron los
resultados técnicos en el historial y los informes. No se editaron
instrucciones permanentes ni se reconcilió la documentación de otros planes.

## Evidencia e historial

### Continuación 2026-11-21

Se auditó la procedencia de los ocho commits locales frente a `origin/develop`:
173 rutas cambiadas, sin archivos sin seguimiento y sin cambios previos en el
worktree. El material añadido corresponde a implementación, contratos de prueba,
fixtures u oráculos de #882; la modificación de una prueba de #509 cambia el
filtro que debe permanecer sin decoder acotado. No se confirmó material
innecesario o no deseado que pueda retirarse sin perder evidencia; cero rutas
borradas. El corpus diferencial externo sigue en `/tmp` y no se copió al repo.

En `codeStreamTest1_TT2`, el segmento 1 es un diccionario de símbolos Huffman
con bitmap colectivo MMR. La ruta bounded falla en la primera fila CCITT;
`jbig2dec` 0.20 también informa un código cero inválido en el mismo MMR. El
BMP entregado con el corpus contradice ambos decoders. `codeStreamTest1_TT3`
también produce avisos de exportación fuera de rango en `jbig2dec`, por lo que
no se modificó el lector aritmético a partir de estos oráculos discrepantes.

Para ampliar evidencia positiva de CCITT, se generó un strip Group 3 2D con
libtiff 4.5.1, `T4Options=1`, `FillOrder=MSB-first`, ocho filas conocidas de
32 píxeles. La ruta pública acotada produjo los 32 bytes esperados con
`K=2`, `K=4` y `K=8`; se añadió una regresión de salida exacta y límite de
31 bytes en `ccitt_bounded.rs`. El generador y TIFF temporales permanecen en
`/tmp`; solo los 38 bytes de codestream generado y los píxeles esperados se
incorporaron como literales de prueba. La conformidad general sigue parcial.

Verificación de esta continuación: `cargo fmt --all -- --check` y
`git diff --check` pasaron; 12/12 pruebas `ccitt_bounded::tests`, 30/30
contratos `issue_882_jbig2_contracts` y 6864/6864 pruebas de biblioteca
(3 ignoradas) pasaron con `--offline --jobs 1 --features compression`.
`cargo test --offline --jobs 1 -p oxidize-pdf --features compression --quiet`
terminó con código 0, incluyendo integración y doctests. La prueba de matriz
de estructura marcada tardó 123,51 segundos y pasó. Esto verifica regresiones
del estado actual, pero no cierra las filas normativas parciales de CCITT/JBIG2
ni autoriza marcar `full-suite-closeout` como completado.

La lectura de T.4 (07/2003), tablas 4 y 5, identificó una brecha adicional:
la extensión opcional de modo sin compresión para líneas 2D está definida,
pero en esa pasada `row_2d` rechazaba `maps::Mode::Extension`. Quedó anotada en la matriz;
Con `T4Options=3`, libtiff siguió emitiendo exactamente el mismo strip que
con `T4Options=1`; habilitar la opción no proporciona un vector de la extensión.

Revisión posterior de logs: los ocho commits de #882 no añaden archivos
`.log` ni hay logs sin seguimiento en el worktree. En `/tmp` había 19 logs
`issue882-*.log`; se retiraron los 18 logs antiguos de tests y clippy,
sin referencias desde el repositorio y sustituidos por la verificación actual.
Se conservó `/tmp/issue882-jbig2-reference-build.log`, que registra
advertencias del software de referencia pertinentes al desacuerdo pendiente.
El repositorio contiene además 1586 logs versionados de trabajos históricos;
no se atribuyeron a estos ocho commits ni se borraron sin revisar su
procedencia y valor como evidencia.

Corrección de alcance tras la observación del usuario: se inventariaron los
1586 logs versionados del repositorio (63 474 278 bytes antes de limpiar).
Se retiraron 19 logs vacíos sin referencias en informes o manifiestos cercanos
y 20 logs idénticos de Kripteia que declaraban 0 archivos y 0 pruebas,
igualmente sin referencias ni inclusión en el inventario de entrega de #666.
Total: 39 rutas retiradas, 7700 bytes de contenido; quedan 1547 logs
versionados, 60 de ellos vacíos. Los vacíos restantes aparecen en manifiestos
o referencias de evidencia; los logs extensos de CI, RED/GREEN y suites finales
se preservaron cuando su procedencia o función probatoria no quedó descartada.
La búsqueda de las 39 rutas borradas en los documentos no encontró enlaces
rotos; `git diff --check` pasó. La primera auditoría limitada a commits locales
fue insuficiente para responder a la petición sobre el repositorio completo.

Decisión posterior del usuario: retirar todos los logs versionados sin
evaluación individual. Se eliminaron las 1586 rutas `.log` originales del
árbol actual y se añadió `*.log` a `.gitignore`. Los manifiestos históricos
que enumeran rutas y hashes de logs se conservan como snapshots de su fecha;
ya no representan el inventario actual. Se corrigieron los cuatro enlaces
Markdown directos a logs para que no apunten a archivos retirados. Los
capturados históricamente siguen disponibles mediante `git show` en los
commits que los contienen.

### Continuación CCITT — EOFB T.6, 2026-11-21

T.6 §2.4.1.1 define EOFB como dos palabras exactas de 12 bits;
§2.4.1.2 limita el relleno posterior a ceros. El marcador Group 4 acotado
aceptaba ceros de más antes de EOFB y no revisaba el relleno. Se añadió una
regresión positiva para un V(0) seguido de EOFB exacto y dos negativas para
el marcador alargado y un bit uno de relleno. Ambas negativas fallaron en RED;
la corrección separa el marcador T.6 exacto del EOL flexible de T.4 y comprueba
solo los bits hasta el límite del byte, para conservar la lectura de planos
MMR consecutivos de JBIG2. Pasan 13/13 pruebas focales CCITT. La matriz y el
contrato de pruebas se actualizaron; CCITT y JBIG2 siguen parciales.
Verificación posterior: 6865/6865 pruebas de biblioteca pasaron con
`--features compression` (3 ignoradas), y 30/30 contratos públicos JBIG2
pasaron; `cargo fmt --all -- --check` y `git diff --check` también pasaron.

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
La prueba de rechazo de 2D en la primera fila permanece. La comprobación de
cadencia numérica de `K` se retiró el 2026-11-22: PDF 1.7 §3.3.5 exige
interpretar igual todos los valores positivos y el vector diferencial de
libtiff coincide con `K=1`, `2` y `4`.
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
- La suite completa de `--lib` ejecutada en esa fase tuvo 6835 éxitos y 16 fallos. Incluía pruebas heredadas que aceptaban datos corruptos, fixtures Page Information de 20 bytes, expectativas de éxito parcial y una regresión de presupuesto de cadena. Este es un resultado histórico anterior a la validación verde indicada en el estado actual.
- La compilación de tests avisa que `decode_file`, `decode_embedded_stream` y `decode_segments` del router heredado no se usan.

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
Mantener `jbig2-conformance` en curso: las muestras positivas TT9/TT10
documentadas abajo confirman dos rutas, pero no resuelven el desacuerdo de TT1
ni la matriz completa.

### Continuación 2026-11-21 — dos muestras JBIG2 positivas

Se añadió solo en `/tmp` un segmento EOF número 3, tipo 51, asociación de
página 0 y longitud 0 (11 bytes) al final de cada copia de
`F01_200_TT9.jb2` y `F01_200_TT10.jb2`. Los originales permanecieron intactos.
Con ese cierre explícito, `decode_file` produjo para ambos una página de
1728 × 2339 cuyo bitmap monocromo coincide byte a byte con el BMP de referencia.
`jbig2dec` 0.20 produjo PBM idéntico al mismo BMP, normalizando orden de filas
y polaridad; TT10 emitió una advertencia sobre el marcador de terminación.
Por ello son evidencia diferencial positiva de la ruta existente, con esa
advertencia registrada, y no una corrección de decodificador pendiente.

SHA-256 de los `.jb2` originales: TT9
`5df3629622b458ddd3ea5f66e6b124c91ed1d62f815474a55e3138784e911b5d`,
TT10 `b5f2db789f47922a68fe9bffa15dc6e6bdc0dbe40aa9ee7cbe0afbf5e43e59f1`.
Los dos BMP de referencia comparten SHA-256
`4b8862e3d88c64c7a0a7d8016c603869a07ff21056f59be74631b66a9be7dd49`.
Las copias, las salidas y el harness permanecen en `/tmp`; la licencia del
corpus no se ha verificado para incorporarlo al repositorio.

### Continuación 2026-11-21 — `EncodedByteAlign`

PDF Reference 1.7, tabla 3.9, especifica bits de relleno `0` antes de la
siguiente línea cuando `EncodedByteAlign=true`. La ruta acotada saltaba esos
bits sin comprobarlos. Una prueba de dos filas cambia un bit de relleno sin
alterar los códigos de las filas: falló en RED y pasa tras validar los ceros.
El decoder solo exige ese relleno si hay otra fila o un marcador `EndOfBlock`;
con `Rows` fijo y sin EOB no lee relleno después de la última fila. Pasan
13/13 pruebas CCITT focales; la cobertura normativa sigue parcial.

### Continuación 2026-11-21 — altura desconocida sin EOB

PDF Reference 1.7, tabla 3.9, permite que `Rows=0` y `EndOfBlock=false`
terminen en el final de los datos del filtro. La ruta acotada rechazaba esa
combinación. Una regresión positiva de una y dos filas completas falló en RED;
la implementación ahora termina en EOD solo después de una fila completa y
permite el relleno del byte final. Un byte adicional con una fila truncada
produce error. Pasan 14/14 pruebas CCITT focales; la matriz completa sigue
parcial.

### Continuación 2026-11-21 — EOD antes de `Rows` y presupuesto

PDF Reference 1.7, tabla 3.9, especifica que con `EndOfBlock=false` el filtro
termina al alcanzar `Rows` o EOD, lo que ocurra primero. La ruta acotada
rechazaba una fila completa con `Rows=2` y salida máxima de un byte: suponía
que debía producir dos filas. La nueva prueba pública falló en RED y ahora
acepta la fila completa, pero rechaza un byte adicional con una fila inválida.
También se acotó la reserva de salida de `Rows=0` antes de insertar filas.

En `EndOfBlock=true`, EOB prevalece sobre `Rows`. Una regresión Group 4 de dos
filas con `Rows=1` falló en RED al usar el límite exacto de asignación. El
presupuesto calcula ahora el espacio temporal solicitado por las dos tablas
de transiciones y la fila, y contempla todas las filas permitidas por el
límite de salida cuando manda EOB. La prueba pasa con 50 bytes de asignación
solicitada y rechaza 49. CCF-04 y CCF-05 continúan parciales por los casos
restantes de la matriz.

La primera detección de EOD fue demasiado temprana: detenía Group 4 dentro
del último byte aunque todavía quedaba otra fila válida. La suite detectó
cuatro regresiones. Ahora se intenta decodificar la fila siguiente y solo
se toma EOD tras una fila completa cuando los bits finales restantes son
relleno cero (como máximo siete bits); una fila adicional válida sigue
sujeta a `Rows` y al límite de salida. La prueba heredada que exigía error
tras una fila completa con `Rows=2` se ajustó al contrato EOD de PDF.
Verificación final: 15/15 pruebas CCITT focales, 6869/6869 pruebas de
biblioteca con `--features compression` (3 ignoradas), `cargo fmt --all --
--check` y `git diff --check` pasan.

### Continuación 2026-11-21 — extensión sin compresión T.4/T.6

Las tablas 4/5 de T.4 y §2.3.1/tabla 4 de T.6 establecen el selector `111`,
códigos de píxeles crudos y salida `0000001T` hasta `00000000001T`. Un vector
Group 3 con primera fila 1D y segunda 2D falló en RED por extensión no
soportada. La ruta `row_2d` reconoce ahora el selector y decodifica los
patrones dentro de la fila; un vector de salida con cuatro blancos y `T=1`
vuelve a modo horizontal y produce exactamente `01000011` (0x43). La misma
secuencia de extensión/salida pasa en Group 4. El selector reservado `110`
falla explícitamente.

T.6 permite que un patrón sin compresión cruce el final de una fila. La ruta
actual carece del estado entre filas necesario para ese caso y lo rechaza
cuando el código crudo alcanza el límite sin salir del modo; también queda
pendiente la entrada desde una línea 1D de T.4. Poppler rechazó los PDF
temporales con `Bad two dim code (0001)`, por lo que no acredita la salida
positiva. Los vectores de prueba se derivaron de las tablas ITU, y hace falta
un oráculo independiente que soporte la extensión. CCF-02/03 siguen parciales.
Verificación: 6870/6870 pruebas de biblioteca pasaron con
`--features compression` (3 ignoradas); `cargo fmt --all -- --check` y
`git diff --check` también pasaron.

### Continuación 2026-11-22 — extensión sin compresión entre filas

La ruta T.6 conserva el modo sin compresión y hasta cinco píxeles pendientes
de un código cuando termina una fila. En esta etapa conservaba además el bit
de color `T` si un código de salida acababa exactamente en el límite de fila;
la comparación diferencial posterior corrigió ese comportamiento. Tres vectores
comprueban patrón de cinco blancos repartido entre filas, salida que termina
en el límite y salida cuyos blancos cruzan el límite; se verifican ambos
bitmaps completos, el límite de salida y la entrada truncada. T.6 §2.3.1
autoriza concatenar los píxeles de ambas filas en un solo patrón.

La entrada T.4 desde una fila 1D reconoce `000000001111`. Una prueba codifica
blanco 3, píxel crudo negro, salida con dos blancos y `T=1`, y la continuación
con un run negro; una segunda fila 2D valida las transiciones de referencia.
El cruce de fila desde esa ruta 1D sigue rechazándose explícitamente. La
semántica T.4 de cruces entre filas, con EOL y etiqueta de modo, requiere
verificación adicional antes de implementarse. La suite de biblioteca pasó
6872/6872 pruebas (3 ignoradas); formato y `git diff --check` pasaron. No se
ha ejecutado la suite de integración tras este cambio.

### Continuación 2026-11-22 — límite de fila en T.4

T.4 §4.2.2 exige EOL al final de cada fila y una etiqueta antes de la
siguiente; T.6 §2.3.1 permite expresamente concatenar el final de una fila y
el comienzo de la siguiente en un único patrón sin compresión. Por ello
CCF-02 se precisó para exigir cierre exacto antes de EOL y rechazo de
patrones que desbordan una fila Group 3; CCF-03 conserva el cruce válido T.6.
Fuentes: https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.4-200307-I%21%21PDF-E&lang=e&type=items
y https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items.

Una prueba RED mostró que un código de salida T.4 con `T=1` terminado justo
en el límite de fila coloreaba indebidamente la siguiente fila 2D de negro
(`0xF0` frente a `0x00`). La ruta Group 3 descarta ahora ese color al cerrar
la fila; la fila siguiente empieza con el elemento imaginario blanco que
define T.4. Vectores de entrada desde 1D y 2D pasan en GREEN. Queda pendiente
el oráculo diferencial independiente para esta extensión. La suite de
biblioteca pasó 6873/6873 pruebas (3 ignoradas).

### Continuación 2026-11-22 — corpus diferencial de modo sin compresión

`oxiarc-tiff` 0.4.2 (Apache-2.0, crate SHA-256
`97e2b503a9677aafc3ff46b12dce9d9f21bd0d7c8dd9925b7e02f77e797211c1`)
se ejecutó fuera del repositorio mediante `compression::encode` y
`compression::decode_into`. Tres strips independientes de 16 × 4 píxeles,
Group 3 1D, Group 3 mixto y Group 4, quedaron congelados en
`uncompressed_rows_match_independent_tiff_encoder`; los tres coinciden con
`aa55cc33f00f9966`. La sonda temporal también confirmó `0x43` para la
extensión dentro de una fila Group 3/4 y dos filas blancas cuando el código
de salida termina exactamente en el límite. Sigue en `/tmp/issue882-oxiarc-probe`.

Ese corpus detectó dos defectos antes no cubiertos: Group 3 rechazaba el
código de salida sin píxeles emitido después del último píxel y antes de EOL;
Group 4 lo interpretaba como inicio de la siguiente fila y cambiaba su color.
Ambos cierres se consumen ahora al final de la fila. La ruta T.6 conserva el
estado cuando un código todavía tiene píxeles pendientes para la fila
siguiente. `oxiarc-tiff` rechaza ese cruce como `Overrun`, por lo que es oráculo
positivo solo para los casos dentro de fila. La suite de biblioteca pasó
6874/6874 pruebas (3 ignoradas). La suite de integración completa sigue
pendiente desde las últimas extensiones. También pasaron formato, diff y
Clippy con `-D warnings` para la biblioteca con `compression`.

### Continuación 2026-11-22 — diagnóstico de IAEX en corpus TT3

La sonda diferencial temporal se repitió contra el worktree actual. La ruta
estricta obtiene `ExportRun = -5` en `codeStreamTest1_TT3`, TT4, TT7,
`codeStreamTest2_TT6` y `codeStreamTest3_TT8`; en TT5 obtiene `-76`.
`text_region/entropy.rs` ahora incluye el tipo y valor del entero en el error
de rango, sin aceptar el dato inválido. El contrato de T.88 §6.5.10 usa
EXRUNLENGTH para avanzar por un array de símbolos exportados; una longitud
negativa no define un tramo válido:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items.

`jbig2dec` 0.20 volvió a emitir para TT3 `exporting more symbols than
available (4294967285 > 3), capping` en el segmento 1 y advirtió que la
región de texto no refería diccionarios y tenía 6 instancias para el conteo
declarado. Su PBM de 64 × 56, SHA-256
`ff3af5d2ad50b984ef6cf597ccde05bb06d29a659340da8bccb67e34b37214dd`,
difiere en 34 bytes de imagen del BMP de referencia normalizado; el BMP tiene
SHA-256 `5c5b7942f62f400ec7a87632ceed2cb40da1e8b909fb4cd175f8f7470fbd575e`.
Esto no prueba que el corpus sea inválido ni que el decoder bounded sea
correcto: ambos decoders llegan a un export run fuera de rango, pero no al
mismo valor. No se cambió el codec con esa evidencia.
`cargo test --offline --jobs 1 -p oxidize-pdf --features compression --lib
--quiet` pasó 6874/6874 pruebas (3 ignoradas), y el contrato de integración
`issue_882_jbig2_contracts` pasó 30/30.

La inspección de `Jbig2DEC.cpp` del software de muestra A20180829 precisa su
alcance como oráculo: en la ruta de diccionario de símbolos lee dos IAEX en
`tempD1` y `tempD2` (líneas 814–815 y 925–926), pero no usa esos valores
después; son sus únicas referencias aparte de la declaración. Su encoder
también escribe dos IAEX de valor cero en una ruta (`Jbig2ENC.cpp` 434–435).
Por tanto, el BMP de muestra no demuestra la exportación normativa de símbolos
de TT3. El siguiente paso era auditar los vectores positivos existentes y
ampliar la cobertura de IAEX; comparar trazas MQ sigue siendo útil si un
vector normativo contradice el decoder actual.

El fixture embebido `annex-h-globals.jb2` + `annex-h-page.jb2`, ya probado por
`public_decode_matches_independent_pixels_and_limits_shared_references`, se
decodificó por separado con `jbig2dec` 0.20. Su PBM de 64 × 56 (SHA-256
`baa8dda5fa5ae1f93d0c89868f9f6a4e2ad2dc247f2fdedaafc289df4564e743`)
coincide en los 448 bytes de píxeles con `!annex-h-samples.bin`, la expectativa
del test público. Los SHA-256 de globals, page y samples son respectivamente
`54ddceaeafc868a733bd6249aaab5383f27b0fecc12e299d3460b9835b1bca3a`,
`8842dc34513354a5f4922fb289e395e4bfb7d6ecaee2f1450bc2c9f8e7c62317` y
`7bbdfdb2a5f10f6a54510dfd6f38e68020267c750923d9893ca7c0a06ac87f91`.
Esta concordancia acredita un camino positivo de diccionario y página, sin
resolver las combinaciones de exportación de TT3 ni la matriz JBG-06 completa.

### Continuación 2026-11-23 — dos imágenes PDF con `JBIG2Globals` compartido

Se añadió `generate_jbig2_pdf_shared_globals_oracle.py`, que crea un PDF de
dos páginas cuyos XObjects `/JBIG2Decode` apuntan al mismo objeto indirecto
`/JBIG2Globals 9 0 R`. `qpdf --check` acepta el PDF y Poppler 24.02.0
extrae samples `bf` para 2×1 y `5f,bf` para 3×2. Los cuatro artefactos
reproducibles y sus SHA-256 constan en `provenance.json`. El contrato público
reutiliza el mismo stream global resuelto para ambos filtros y comprueba los
límites exactos de salida (1/0 y 2/1). El mismo contrato abre el PDF con
`PdfDocument`, resuelve los dos XObjects y decodifica sus streams con
`decode_stream_with_limit`, que resuelve la referencia indirecta al objeto
global 9. JBG-13 sigue parcial: faltan otras combinaciones de segmentos
entre streams.
