# Plan TDD — decodificación completa y acotada de JBIG2 y CCITT (#882)

Issue: #882 — Support bounded CCITT and JBIG2 stream decoding — https://github.com/bzsanti/oxidizePdf/issues/882

Continuación 2026-11-23, JBG-07/HSKIP de dos planos: un nuevo fixture
combina tres patrones rectangulares MMR, dos planos aritméticos y un grid
con una celda omitida y otra visible. T.88 §6.6.5.1 omite la primera;
la reconstrucción XOR selecciona el patrón diagonal de 2×3. La ruta
acotada y `jbig2dec` 0.20 producen filas `80 40 80`; el filtro PDF
devuelve `7f bf 7f` con límite 3 y rechaza 2. Poppler 24.02.0 deja la
página blanca por su cálculo conocido de `HSKIP`; su salida no es oráculo
positivo. El generador, PDF y hashes están en `provenance.json`. JBG-07
sigue parcial por más geometrías, planos y variantes.

Continuación 2026-11-23, JBG-07/HSKIP mixto: un grid aritmético de dos
celdas y dos patrones omite la celda x=-1 y decodifica en x=0 el patrón
negro. El stream `arithmetic-halftone-skip-mixed-page.jb2` reproduce P4
1×1 `0x80` con `jbig2dec` 0.20. El filtro PDF acotado devuelve `0x7f`;
Poppler 24.02.0 deja la página blanca por su cálculo de `HSKIP`, aunque
no avisa de error. `qpdf --check` acepta el PDF. El contrato
público comprueba también Output 1/0. Los hashes, el generador y la
configuración están en `provenance.json`. Los tres fixtures anteriores
del mismo generador conservan sus hashes tras regenerarse. La matriz
JBG-07 sigue parcial por otros patrones, grids y planos.

Continuación 2026-11-23, JBG-07/JBG-14: si `HENABLESKIP` deja todas las
celdas del grid fuera de la región, la ruta aritmética ya no reserva planos,
índices ni contextos MQ innecesarios. Sigue comprobando la terminación MQ y
devuelve el bitmap inicial. Una prueba RED/GREEN fija la frontera de
asignación en 258/259 bytes para dos patrones y dos celdas descartadas;
una terminación truncada falla. La matriz de semitonos sigue parcial.

Continuación 2026-11-23, CCF-05: se quitó el límite fijo de entrada de
64 MiB y el recorte fijo de salida de 256 MiB de las rutas CCITT acotadas.
Los límites predeterminados conservan esos valores; los presupuestos
configurados mayores ahora se respetan. Una prueba RED/GREEN decodifica
una fila T.6 de un stream de 64 MiB + 1 byte con presupuesto suficiente y
comprueba que la API de compatibilidad conserva el rechazo anterior.
La matriz CCF-05 sigue parcial por las demás fronteras y dimensiones.

Continuación 2026-11-23, JBG-04/TT8: `probe_t88_colour_oracle.py` normaliza
la sección T.45 del ZIP oficial de triples RGB directos a cinco IDs y una
paleta tipo 54, después de reparar IAEX/referencias/flags/EOF. La ruta acotada
ya pasa NCOMP/COMPLEN y falla en `RefineFlag=-3806`. Una variante sin color
con idéntica entropía de texto falla también en `jbig2dec` 0.20 con
`reference image dimensions negative`. El BMP de TT8 no es un oráculo
positivo para texto coloreado; la sonda y los hashes quedan en la auditoría.

Continuación 2026-11-23, CCF-03/T.6 sin compresión: [T.6 §2.3.1](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items)
concatena los últimos píxeles de una fila con los primeros de la siguiente.
Un vector de tabla 4 con cinco blancos atraviesa tres filas de dos píxeles;
otro código de salida con cuatro blancos atraviesa cuatro filas de un píxel.
El segundo falló en RED porque el bit final de relleno detenía el bucle antes
de emitir los píxeles pendientes. La ruta ahora espera a vaciar ese estado.
Además, con `EndOfBlock=false` y `Rows=4`, PDF 1.7 §3.3.5 permite detenerse
tras cuatro filas aunque el código sin compresión contenga la quinta; el
decoder ya no exige el código de salida en ese corte. `Rows=0`, truncamiento
y límite de salida se prueban por separado. `oxiarc-tiff` 0.4.2 declara
soporte de modo sin compresión, pero su decoder rechaza un código que excede
el ancho de la fila; no sirve como oráculo diferencial de este cruce. Los
vectores son normativos derivados de la tabla, sin atribuirles concordancia
independiente.

Continuación 2026-11-23, JBG-02/JBG-04/Work: la importación de símbolos
recorre dos veces las referencias y clona los símbolos exportados; la
selección de tablas Huffman recorre otra vez las referencias. Esos recorridos
ahora reservan Work antes de ejecutarse. La regresión RED/GREEN de dos
referencias fija las fronteras 3/4 para símbolos y 1/2 para tablas; el
contrato de un símbolo real ajustó su frontera 471/472 a 475/476. Pasan
los 71 contratos públicos JBIG2. El soporte de color intermedio indexado
permanece pendiente: su refinamiento requiere semántica verificable de
propagación de color.

Continuación 2026-11-23, CCF-01/02/04: el generador libtiff original
incluye ahora seis anchos adicionales (128, 256, 511, 1728, 1729, 2048).
El fixture reproducido con libtiff 4.5.1 contiene 110 strips de 12 filas:
44 Group 3 1D, 44 Group 3 mixtos y 22 Group 4. La prueba diferencial
`group3_and_group4_match_libtiff_across_widths_and_row_patterns` pasa para
todos los anchos y combinaciones existentes de parámetros. El SHA-256 nuevo
del fixture es `feaea74ca71199120bea8e74b01c9788b95aeea1520ea4a084cf5a6a7ea539bb`.
La cobertura CCITT sigue parcial para otras variantes y errores.

Continuación 2026-11-23, CCF-01/02/04: ocho anchos adicionales (20, 24,
48, 129, 255, 257, 1024 y 4096) llevan el corpus libtiff a 150 strips de
12 filas: 60 Group 3 1D, 60 Group 3 mixtos y 30 Group 4. La prueba
`group3_and_group4_match_libtiff_across_widths_and_row_patterns` pasa con
los nuevos casos. SHA-256 del fixture:
`72a4550826aef9b57370a543d28407da73475f4fb6c513a984e779a6fba5e756`.
La matriz conserva estado parcial por los modos y errores que aún carecen de
oráculos independientes.

## Estado actual y relevo — 2026-11-22

Continuación 2026-11-23, JBG-04/color/TT8: tras recodificar IAEX y reparar
metadatos en una copia temporal, el parser alcanza la sección T.45 de texto
y rechaza `NCOMP=3`. T.88 §6.4.12.2 exige `NCOMP=1`, `COMPLEN=1` para los
IDs de paleta de texto JBIG2. TT8 no es oráculo positivo de la extensión
normativa; falta un stream cromático externo conforme. La validación se
mantiene estricta.

Continuación 2026-11-23, JBG-02/JBG-03/TT7: el script de reparación admite
el caso de plantilla extendida. Corrige IAEX, referencia, retención y EOF,
y activa el bit 2 standalone requerido para 12 AT. El stream SHA-256
`b8cc3c15fd7c1f15b979b9ccb83d27616028f1bfe300363043c1d4bfff5868a2`
produce 448 bytes idénticos entre `decode_file` y el BMP del ZIP tras
invertir filas. `jbig2dec` 0.20 rechaza 12 AT como NYI; queda un solo
oráculo externo y la licencia de los datos sigue sin verificarse.

Continuación 2026-11-23, JBG-02/TT5: tras corregir IAEX y las referencias
en una copia temporal, el segundo diccionario sigue inválido: RA1 del
refinamiento está en `(0,0)`, el píxel actual que T.88 §6.3.5.3 prohíbe.
`decode_file` lo rechaza y `jbig2dec` 0.20 informa que el píxel adaptativo
está fuera del campo. Recodificar con RA1 `(-1,-1)` revela otra omisión:
la rama de refinamiento de `Jbig2ENC.cpp` tiene comentada la emisión OOB
de `IADW`; `jbig2dec` avisa que falta el fin de clase y `decode_file`
rechaza símbolos excesivos. Activar temporalmente esa emisión cambia dos
bytes MQ pero no resuelve el fallo diferencial. No se modifica el decoder;
hay que rastrear agregación/entropía y construir un vector conforme.

Continuación 2026-11-23, JBG-02/TT3 y TT4 reparados: un script reproducible
(`repair_t88_symbol_oracles.py`) transforma ambos archivos del ZIP oficial
sin incorporar bytes ajenos al repositorio. Corrige IAEX `[0,3]`, retención
del diccionario, referencia de texto y EOF. Los streams SHA-256
`e43a4b52708eb0b8fe8e4bdbfaddf80c5c4995d3b863341b6f547025003d77a9`
y `23d7d6cc8d6e9969c5eb482755c7b0e6a081e0e3d421a9025a8bf7dff5e13032`
producen 64×56/448 bytes idénticos entre `decode_file`, `jbig2dec` 0.20 y
sus BMP del paquete tras ordenar las filas. `jbig2dec` avisa de terminación
MQ; la licencia de los datos no se verificó. Quedan otras clases de altura,
refinamiento/aggregación y oráculos normativos antes de cerrar JBG-02.

Continuación 2026-11-23, JBG-02/IAEX: auditoría de TT3/TT4/TT5/TT7, TT6
y TT8 del ZIP oficial T.88. Los diccionarios declaran 2–3 símbolos
nuevos/exportados y usan la rama aritmética sin refinamiento;
`Jbig2ENC.cpp` codifica solo dos runs IAEX cero y termina MQ. T.88 §6.5.10
requiere que los runs alcancen todos los símbolos. El decoder de muestra lee
esos valores sin aplicarlos; `jbig2dec` produce para TT3 un PBM distinto del
BMP del ZIP. La relación entre fuente y archivos se infiere de las cabeceras
del mismo paquete, sin traza bit a bit. Estos archivos no son oráculos
positivos de exportación. La fila symbol dictionary continúa parcial; hacen
falta vectores conformes de más clases de altura y refinamiento/aggregación.

Continuación 2026-11-23, CCF-06/API de documento: los valores escalares
indirectos dentro de `DecodeParms` (p. ej. `Columns` y `EndOfBlock`) llegaban
sin resolver al decoder CCITT. La prueba falló en RED con “Columns must be an
integer”; ahora `PdfDocument` resuelve las referencias de parámetros
reconocidos antes del filtro y conserva el rechazo de ciclos/tipos inválidos.
El strip T.4 de una fila decodifica `ff` con Output 1; Output 0 falla.
Los parámetros directos de la ruta sin documento mantienen su contrato.

Continuación 2026-11-23, JBG-07/grid MMR fraccionario: el grid 3×2
`101/010` con origen `(256,256)` y vectores `(384,128)` sobre página 5×4
produce bitmap nativo `08,40,10,00` y samples PDF `f7,bf,ef,ff`.
Poppler 24.02.0 y `jbig2dec` 0.20 coinciden; el contrato público verifica
ambas salidas y Output 3 falla/4 pasa. Fixture y hashes en `provenance.json`.
JBG-07 sigue parcial para skip y otras combinaciones de planos y vectores.

Continuación 2026-11-23, JBG-07/grid MMR rotado: la cuadrícula 3×2
`101/010` con origen fijo `(512,512)` y vectores `(0,256)/(256,0)` sobre
página 4×3 produce raster nativo `20,10,20` y samples PDF `df,ef,df`.
Poppler 24.02.0 y `jbig2dec` 0.20 coinciden; `qpdf --check` acepta el PDF.
El contrato público verifica ambas salidas y Output 2 falla/3 pasa. El
fixture y hashes están en `provenance.json`. JBG-07 sigue parcial para
skip, vectores fraccionarios y combinaciones restantes de planos.

Continuación 2026-11-23, JBG-07/grid MMR desplazado: una variante del
grid 3×2 usa origen fijo `(256,256)` sobre página 4×3. Poppler 24.02.0
extrae samples `ff,af,df` y `jbig2dec` 0.20 bitmap nativo `00,50,20`;
la ruta pública coincide con ambos y fija Output 2 falla/3 pasa. El
fixture, PDF y hashes de oráculos están en `provenance.json`. El modo
original del generador conserva su hash. JBG-07 sigue parcial para otros
offsets, vectores, skip y combinaciones de planos. En CCF-03, un PDF
temporal con el strip T.6 que cruza filas fue rechazado por Poppler con
`Bad two dim code`; su salida parcial no cuenta como oráculo positivo.

Continuación 2026-11-23, CCF-06/predictor: `lzw-predictor-ccitt.pdf` coloca
un predictor PNG 15 en `DecodeParms[0]` de LZW y los parámetros de CCITT
en `DecodeParms[1]`. LZW entrega `00 98`; el predictor deja `98` para una
fila T.4 blanca 8×1. `qpdf --check` pasa y Poppler 24.02.0 extrae PNG con
scanline `00 ff`; la ruta acotada devuelve `0xff` con límite 2 y falla con
1. El PDF y PNG tienen hashes en `provenance.json`; las cadenas anteriores
conservan sus hashes. CCF-06 sigue parcial por otros órdenes y predictores.

Continuación 2026-11-23, JBG-13/API-05-06/`Filter` indirecto: una nueva
variante del PDF de dos imágenes sitúa `/FlateDecode` en el objeto 11 y
lo refiere desde el stream global 9; `DecodeParms` PNG sigue en 10.
`qpdf --check` pasa y Poppler 24.02.0 extrae `bf` y `5f,bf`. La ruta
Rust fallaba en RED con `invalid JBIG2Globals Filter type`.
`PdfDocument` ahora resuelve nombres y arrays de `Filter` en los streams
normales y globales, incluidos elementos indirectos de array, con rechazo
de ciclos y tipos erróneos. El PDF previo con nombre directo conserva su
hash. JBG-13 y API-05 siguen parciales por las otras variantes.

Continuación 2026-11-23, API-05/`DecodeParms` nulo indirecto: un documento
PDF puede referir indirectamente a un valor `null` válido para indicar
ausencia de parámetros. `resolve_decode_parms_entry` rechazaba ese caso
aunque aceptaba el `null` directo. Una prueba RED con un filtro único y
otra entrada nula dentro de un array de dos filtros reprodujeron la brecha;
el helper ahora acepta el `null` resuelto. Ambas rutas producen `0x98` y
conservan los límites de salida. Referencia normativa: PDF Reference 1.7
§3.3.7. API-05 sigue parcial para las demás combinaciones.

Continuación 2026-11-23, JBG-13/API-05-06/globals filtrados: una variante
del PDF de dos imágenes comparte el stream global 9, comprimido con Flate
y predictor PNG cuyos `DecodeParms` están en el objeto indirecto 10.
Poppler 24.02.0 extrae los mismos samples `bf` y `5f,bf`, y `qpdf --check`
pasa. Una prueba RED mostró que `PdfDocument` resolvía la referencia al
stream global pero pasaba su `DecodeParms` interno sin resolver al filtro.
`resolve_jbig2_globals` resuelve ahora esos parámetros con el mismo helper
que los streams normales. La prueba pública abre el PDF y verifica ambos
XObjects y el límite intermedio 22 falla/23 pasa. El generador conserva
byte a byte el PDF anterior. JBG-13 sigue parcial por más combinaciones.

Continuación 2026-11-23, CCF-06/ASCII85+LZW: se añadieron dos órdenes de
tres filtros, `ASCII85Decode→LZWDecode→CCITTFaxDecode` y el inverso, con
`DecodeParms` de CCITT en índice 2. Un codificador original de códigos LZW
de 9 bits (Clear, literal, EOD) permite reproducir ambos PDF. `qpdf --check`
los acepta y Poppler 24.02.0 extrae una fila blanca 8×1 (`00 ff` en PNG)
en los dos; los hashes constan en `provenance.json`. La ruta pública produce
`0xff` con límite intermedio 4 y falla con 3. Los cuatro PDF de cadenas
anteriores conservan sus hashes. CCF-06 sigue parcial por otras
combinaciones y predictores.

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

### Continuación 2026-11-23 — presupuesto del despacho de filtros

La ruta acotada y la decodificación de `JBIG2Globals` cargan ahora al
presupuesto compartido el almacenamiento de la lista de nombres de filtros
y una unidad de Work por cada etapa. Una regresión RED/GREEN fija la frontera
de Allocation de un `ASCIIHexDecode` global vacío en
`256 + size_of::<&str>()` y la de Work en 4; las pruebas existentes de
cadenas se actualizaron con ese coste. Pasan las 12 pruebas focales de
globals y la suite `--lib` completa (6977 correctas, 3 ignoradas). API-06
y JBG-13 permanecen parciales según la matriz de cobertura.

### Continuación 2026-11-23 — plantillas aritméticas de halftone

El generador del subconjunto Annex H crea variantes de plantilla halftone
0, 2 y 3, con y sin HENABLESKIP y grid desplazado. Las tres variantes sin
skip coinciden en 448 bytes de raster entre la ruta pública, Poppler 24.02.0
y `jbig2dec` 0.20. Las variantes con skip para plantillas 2 y 3 coinciden
con `jbig2dec`, pero Poppler informa bytes sobrantes y da píxeles distintos.
La variante de plantilla 0 con skip deja bytes aritméticos sin consumir;
la ruta acotada la rechaza. Los hashes y el alcance de cada sonda constan
en la auditoría. JBG-07 continúa parcial: se necesita codificar una muestra
que omita celdas en el propio stream aritmético y contrastar su salida con
oráculos independientes antes de cerrar HENABLESKIP.
Pasan los 73 contratos públicos JBIG2, formato, Clippy con `-D warnings`
y `git diff --check`. Una ejecución de la suite completa del paquete con
`--features compression` no emitió resultados tras varios minutos y se
interrumpió; no se registra como validación de este estado.
La suite de biblioteca del estado actual sí termina: 6979 pruebas correctas,
3 ignoradas, 0 fallos (`cargo test --offline --jobs 1 -p oxidize-pdf
--features compression --lib --quiet`). Se ensayó recortar entre uno y cuatro
bytes finales de la región con plantilla 2 y skip: Poppler deja de avisar
por bytes sobrantes al quitar dos, pero `jbig2dec` advierte entonces que no
encuentra el marcador aritmético de terminación y sus píxeles siguen sin
coincidir. El recorte no constituye un oráculo válido ni se incorporó al
repositorio.

### Continuación 2026-11-23 — puerta de integración Flate

La primera repetición global con cuatro jobs llegó a las pruebas de
integración y encontró un fallo en
`caller_limit_cannot_raise_the_absolute_flate_cap`: la ruta acotada
agotaba Work a 256 MiB por el cargo del despacho de filtro antes de emitir
el error de Output que esperaba la aserción. La prueba se ajustó para aceptar
ambos límites en esa ruta; la ruta heredada conserva su expectativa exacta
de Output. La prueba focal pasó.
La repetición terminó con código 0:
`cargo test --offline --jobs 4 -p oxidize-pdf --features compression --quiet`
pasó biblioteca, integración y documentación; en biblioteca fueron 6979
correctas y 3 ignoradas. La prueba de integración lenta
`test_complete_matrix_preserves_nested_shape_actualtext_and_sparse_mcids`
también terminó correctamente. Formato y `git diff --check` pasan.

### Continuación 2026-11-23 — amplitud diferencial CCITT Group 4

La prueba de ida y vuelta con el codificador y decodificador `fax` amplía
su matriz de 11 a 138 anchos, con doce filas cambiantes y ambas polaridades
para la ruta acotada. Pasa el caso focal. Una sonda temporal activó las
opciones de extensión sin compresión de libtiff para el corpus de 110 strips,
pero produjo bytes idénticos; no se incorporó como oráculo de esa extensión.
El lector libtiff 4.5.1 aplicado a un TIFF temporal de la extensión T.6
entre filas informó `Uncompressed data (not supported)`; tampoco aporta
un oráculo para el cruce. Formato, Clippy y `git diff --check` pasan después
de ampliar la prueba de anchos.

### Continuación 2026-11-23 — cierre de diccionarios Huffman

Una prueba pública añadió un byte `0x5a` al cuerpo del diccionario Huffman
del fixture de exportación y actualizó la longitud del segmento. El decoder
lo aceptaba en RED porque `decode_huffman` devolvía los símbolos tras los
runs de exportación sin verificar la posición final del lector. Ahora descarta
solo los bits restantes del último byte, como prescribe T.88 §7.1, y rechaza
los bytes completos posteriores. Pasan la regresión, el fixture original y
las 35 pruebas focales de diccionarios. `jbig2dec` 0.20 tolera el byte extra;
el rechazo es una validación estricta propia. La fila JBG-02 sigue parcial.

### Continuación 2026-11-23 — cierre de regiones de texto Huffman

La misma mutación de un byte adicional, aplicada a la región de texto 18
del fixture de exportación, falló en RED: `Entropy` solo verificaba el fin
de bloques aritméticos. El cierre común comprueba ahora la posición del
lector Huffman, sin examinar los bits de relleno del último byte. La prueba
GREEN y los fixtures originales pasan; el mismo cierre alcanza los
diccionarios Huffman con refinamiento. Pasan 75 contratos públicos JBIG2,
6979 pruebas de biblioteca (3 ignoradas), formato, Clippy con `-D warnings`
y `git diff --check`. La suite global completa con compresión se repitió
después del segundo ajuste y terminó con código 0, incluidos integración y
documentación. JBG-04 sigue parcial.

### Continuación 2026-11-23 — región genérica de cero filas

Una región genérica MMR de longitud indeterminada con cero filas reales y
sin datos codificados continúa siendo válida. Al insertar un byte antes
del marcador, la ruta lo descartaba porque el caso `height=0` omitía el
decoder. La regresión falló en RED y pasa tras rechazar datos codificados
cuando no hay filas. Pasan los tres contratos focales de esta familia.
La suite completa con compresión terminó con código 0 después del cambio;
pasaron 6980 pruebas de biblioteca, 3 ignoradas y los 75 contratos públicos
JBIG2. También pasan formato, Clippy y `git diff --check`. JBG-03 permanece
parcial por otras variantes de framing.

### Continuación 2026-11-23 — cierre MMR genérico con longitud conocida

T.88 §6.2.6 permite EOFB opcional cuando se conoce la longitud del bloque.
La ruta genérica MMR consumía las filas y descartaba el resto del segmento.
Una regresión pública añadió `0x5a` tras el bitmap de una región genérica
auxiliar 1×1; falló en RED y pasa al exigir que el resto sea exclusivamente
un EOFB opcional o los bits del último byte, sin bytes completos extra
cuando no hay EOFB. Una variante con el EOFB de
24 bits tras el código de fila sigue decodificando el mismo píxel. El
consumo de planos halftone permanece separado. Pasan 77 contratos públicos
JBIG2 y 6980 pruebas de biblioteca (3 ignoradas). La suite completa con
compresión terminó con código 0 después de este cambio; formato, Clippy y
`git diff --check` también pasan. JBG-03 sigue parcial.
El modo `--generic-eofb` del generador auxiliar reproduce el stream temporal
(SHA-256 `433404ef66e1af645e491a642afab029b294c8d8dec45ecc24d158082ea5ee86`)
y su PDF (SHA-256
`eac6ea32b3f079f6843cde4521f32eebc9a49c9654f2a82e3740d0f9d1230097`).
`qpdf --check` pasa y Poppler 24.02.0 extrae un píxel negro. `jbig2dec`
0.20 rechaza el segmento genérico intermedio como no implementado; el
oráculo externo positivo de esta variante es Poppler.

### Continuación 2026-11-23 — EOFB obligatorio en planos MMR

T.88 §6.2.6 exige EOFB en los planos de gris de halftone, ya que la
longitud de cada plano se determina por ese marcador. Los fixtures libtiff
conservan sus EOFB. Nuevas mutaciones del marcador en regiones de uno y
dos planos se rechazan como datos inválidos; los cinco contratos focales
siguen pasando. La ruta existente con `EndOfBlock=true` y `Rows=0` ya
cumplía esa condición. JBG-07 sigue parcial por el resto de sus variantes.

### Continuación 2026-11-23 — MMR de patrones sin EOFB

T.88 §6.2.6 permite omitir EOFB en diccionarios de patrones porque la
longitud del bloque MMR se conoce por el segmento. Los contratos públicos
confirman el mismo raster al retirar el marcador de dos diccionarios
libtiff (2 patrones 1×1 y 16 patrones 4×4) y rechazan un byte completo
añadido a cada bloque sin EOFB; con EOFB, el byte restante se salta. El
modo `pattern_no_eofb` del generador reproduce
un PDF que Poppler 24.02.0 renderiza como P4 2×1 con raster `0x40`, igual
que la ruta acotada. El PDF y el stream temporal tienen SHA-256
`3dcfdfd999c896c393aa98c4a76a4fa7cb54ae00329280881c170fcdddd2c4f8`
y `d123868d63316e6e536bb6c1208630ce5bb12beee80fbd0df9de4f9be95c12ce`,
respectivamente. JBG-08 permanece parcial por las demás combinaciones.

### Continuación 2026-11-23 — relleno bruto de diccionario Huffman

T.88 §6.5.9 exige bits de relleno cero en cada fila de un bitmap colectivo
sin compresión (`BMSIZE=0`). Un contrato público deriva del fixture MMR
un diccionario Huffman con tabla B.1 y símbolo 2×1 bruto `0x80`;
el raster no cambia. La mutación `0x81` del último byte pasaba en RED
porque los bits sobrantes se ignoraban. La ruta acotada comprueba ahora
el último byte de cada fila y rechaza esa mutación. Una variante de dos
filas acepta la segunda fila `0x00` y rechaza `0x01` en esa fila, incluso
cuando queda fuera de la página visible. Al ampliar la página y región
a 2×2, dos filas brutas `0x80, 0x80` renderizan ambas filas y `0x81`
en la segunda se rechaza. Una tercera variante cambia el
ancho del símbolo a ocho píxeles: acepta `0xff` sin relleno y renderiza
`0xc0` en la página de dos píxeles. Pasan los 77 contratos
públicos JBIG2, 6980 pruebas de biblioteca con compresión (3 ignoradas),
formato, Clippy y `git diff --check`. JBG-02 permanece parcial.

### Continuación 2026-11-23 — perfiles duplicados en acceso aleatorio

T.88 §7.4.12 permite como máximo un segmento de perfiles por página.
La validación temprana capturaba duplicados secuenciales, pero un archivo
de acceso aleatorio con perfiles 2 y 3 asociados a la misma página
devolvía `Ok`: todas las cabeceras se examinaban antes de poblar el mapa
de perfiles. La prueba pública falló en RED. `process_profiles` rechaza
ahora el duplicado al comenzar el pase de datos, antes de reservar la lista;
los casos secuencial y
aleatorio pasan. Un archivo aleatorio de dos páginas con perfiles propios
distintos mantiene ambas páginas idénticas al fixture original. Pasan 77
contratos públicos JBIG2, 6980 pruebas de
biblioteca con compresión (3 ignoradas), formato, Clippy y
`git diff --check`. JBG-12 permanece parcial.

### Continuación 2026-11-23 — MMR de longitud conocida tras EOFB

T.88 §6.2.6 distingue bytes completos extra sin EOFB, que la ruta acotada
sigue rechazando, de bytes que restan después de que EOFB haya terminado
un bloque de longitud conocida. El caso `EOFB + 0x5a` falló en RED y ahora
conserva el raster de una región genérica y de dos diccionarios de
patrones. El cierre JBIG2 salta también los bits restantes del último
byte; regiones genéricas y planos halftone con bits de relleno no nulos
decodifican el mismo bitmap. Poppler 24.02.0 coincide para la región
genérica con byte posterior y para los rellenos no nulos genérico y
halftone. El modo `--generic-eofb-trailer` reproduce PDF SHA-256
`15a01aef6f6ced8ae6544bd2a1872a9c774f611f5eaf293e4f1b05c6854d456d`
y stream SHA-256
`f46f9f6cc80cdedfde9881c88d799599724630199811c9ac4f771d1702c0f3d8`.
Pasan 77 contratos públicos JBIG2, 6980 pruebas de biblioteca con
compresión (3 ignoradas), formato, Clippy y `git diff --check`.
JBG-03/JBG-07/JBG-08 continúan parciales.

### Continuación 2026-11-23 — BMSIZE Huffman y EOFB

El fixture de diccionario de símbolos MMR permite variar `BMSIZE` por
su tabla Huffman personalizada sin alterar el resto del flujo. Un nuevo
contrato público confirma el mismo raster con bloque de dos bytes sin
EOFB y con bloque de seis bytes (`EOFB + 0x5a`), y rechaza un bloque de
tres bytes que añade `0x5a` sin marcador. La regla de T.88 §6.2.6 queda
probada en esta ruta además de regiones genéricas y patrones; falta
oráculo externo para las mutaciones de símbolos. Pasan 78 contratos
públicos JBIG2, formato y `git diff --check`; JBG-06 sigue parcial.

### Continuación 2026-11-23 — tercer renglón de recuperación CCITT

El probe C propio `probe_ccitt_recovery_libtiff.c` coloca los strips de
`generate_ccitt_recovery_oracle.py` en TIFF Group 3 1D 8×3. Libtiff 4.5.1
lee `ff 00 00` en el control y en el strip dañado, con advertencia de
longitud 9 para su segunda fila. Confirma que la tercera fila codificada
es blanca; no aplica la sustitución PDF de la segunda fila, por lo que
no constituye un oráculo completo de `ff ff 00`. Fuente MIT, hashes y
resultado constan en `provenance.json`. CCF-04 sigue parcial.

### Continuación 2026-11-23 — stripes JBIG2 de tamaño máximo cero

T.88 §7.4.8.6 permite que una página de altura conocida declare el bit
`striped` sin usar `End of stripe`; también permite que la primera stripe
de una página de altura desconocida termine en la fila cero cuando el
máximo declarado es cero. Un contrato público falló en RED porque la
ruta acotada rechazaba cualquier máximo cero. Ahora decodifica ambos
casos, rechaza una stripe que termina en la fila uno y asigna inicialmente
una sola fila a páginas de altura desconocida, independientemente del
máximo declarado. Con máximo 32 767, la página de 8×1 cabe en un
presupuesto de asignación de 20 000 bytes. Poppler confirma el raster de
la variante de altura conocida en PDF; la de altura desconocida conserva
solo la comprobación normativa porque Poppler informa `invalid width/height`.
Pasan 79 contratos públicos JBIG2. JBG-11/JBG-14 permanecen parciales.

### Continuación 2026-11-23 — caracteres UCS-2 en comentarios JBIG2

T.88 §7.4.15.2 define los comentarios de dos bytes como UCS-2. La
validación de terminadores admitía unidades sustitutas `D800–DFFF` en
nombres y valores. Un contrato de página completa falló en RED y ahora
rechaza esos casos, mientras acepta U+0438. Se corrigieron los dos casos
negativos anteriores para que incluyan una página completa y comprueben
el motivo de error; antes podían pasar solo porque faltaba la página.
JBG-12 sigue parcial.
Pasan 80 contratos públicos JBIG2 y 6980 pruebas de biblioteca con
`compression` (3 ignoradas), además de formato, Clippy y `git diff --check`.

### Continuación 2026-11-23 — límites CCITT de anchura y `K`

El corpus libtiff de 110 strips confirma que `K=i64::MAX` decodifica
igual que los demás valores positivos en Group 3 mixto y que
`K=i64::MIN` conserva Group 4, conforme a PDF 1.7 tabla 3.9.
Una fila T.6 V(0) de 500 000 píxeles falló en RED con
`working buffers exceed the decoder limit` pese a disponer de scratch
4 500 016, output 62 500 y Work 500 008 exactos. El tope interno de
4 MiB se aplica ahora solo a la API sin presupuesto; `DecodeBudget`
controla la ruta pública. La prueba comprueba límite exacto y uno menos
en asignación, salida y trabajo. CCF-02/03/05 siguen parciales.
Pasan 6981 pruebas de biblioteca con `compression` (3 ignoradas), 80
contratos públicos JBIG2, formato, Clippy y `git diff --check`.

### Continuación 2026-11-23 — scratch MMR compartido con JBIG2

El helper T.6 también rechazaba una región JBIG2 MMR de 500 000×1
después de que la ruta JBIG2 hubiera cargado sus 4 500 016 bytes de
scratch al presupuesto. Un contrato público falló en RED con el tope
fijo de 4 MiB. El helper recibe ahora explícitamente ese tope solo
para las llamadas CCITT sin presupuesto; la región JBIG2 devuelve
62 500 bytes blancos y un límite Allocation de 4 000 000 la rechaza.
JBG-03/JBG-14 siguen parciales.
Pasan 81 contratos públicos JBIG2 y 6981 pruebas de biblioteca con
`compression` (3 ignoradas), además de formato, Clippy y `git diff --check`.

### Continuación 2026-11-23 — tres patrones MMR 2×3

Un generador C propio usa libtiff para codificar tres patrones 2×3 y
dos planos MMR 3×1. El grid selecciona índices `[2,0,1]` de un
diccionario con `GRAYMAX=2`, caso no potencia de dos. La ruta pública
produce filas nativas `8c 4c 8c` y samples PDF `73 b3 73`, límite
3 aceptado/2 rechazado. `qpdf --check` pasa y Poppler 24.02.0
`pdfimages -png` extrae los mismos samples exactos. Se conserva el
stream y los cuatro strips propios en fixtures; fuentes, hashes y alcance
de oráculos constan en `provenance.json`. Un cuarto strip cambia el
plano bajo para formar el índice inválido 3; se rechaza explícitamente
sin imagen parcial. JBG-07/JBG-08 siguen parciales.
Pasan 82 contratos públicos JBIG2, formato, JSON de procedencia y
`git diff --check`; la última ejecución completa de biblioteca conserva
6981 pruebas correctas y 3 ignoradas.

### Continuación 2026-11-23 — operador efectivo en páginas de color

El renderizador de páginas en color aplica REPLACE a sus capas. Una
región binaria inmediata con operador OR en una página de color cuyo
operador predeterminado también era OR llegaba a esa ruta y se devolvía
como si fuera REPLACE. Se añadió una comprobación del operador efectivo
antes de componer y un caso que exige rechazo explícito. Las regiones de
color con REPLACE conservan sus píxeles y cobertura verificados. JBG-11
y la cobertura completa de operadores de color siguen parciales.
Pasan los 56 tests del módulo JBIG2 acotado, los 82 contratos públicos
JBIG2, formato y `git diff --check`. No se hizo commit parcial.

### Continuación 2026-11-23 — halftone con grid vacío

Dos fixtures reproducibles usan un diccionario de dos patrones MMR
y un grid 0×1 en una página 2×1. El contrato público falló en RED
por `zero bitmap dimension`; la ruta acotada devuelve ahora el bitmap
regional predeterminado sin crear buffers de dimensión cero. Una
revisión posterior de T.88 §6.2.6 y Annex C corrigió el caso MMR:
su bitplane exige EOFB aunque no haya píxeles; el fixture actual lo
contiene y el payload vacío se rechaza. El plano aritmético conserva
su terminador `ff ac`. Poppler extrae samples PDF `ff`, pero advierte
tres bytes extra para el EOFB MMR; `jbig2dec` rechaza el ancho cero.
El resultado MMR no cuenta como oráculo diferencial conforme y
JBG-07 permanece parcial. No se hizo commit parcial.

### Continuación 2026-11-23 — sintaxis halftone en la API heredada

Se eliminaron tres aceptaciones incorrectas en la ruta pública heredada:
`GRAYMAX=u32::MAX` ya no provoca un pánico por `+1`; el encabezado
halftone exige los 21 bytes que incluyen los dos componentes del vector
del grid; los operadores reservados 5–7 y los bits MMR de plantilla/skip
se rechazan en lugar de convertirse en OR o decodificarse. Cada defecto
se comprobó primero con un test RED. La ruta acotada ya validaba los
campos de los segmentos. Pasan 25 tests del módulo halftone, 58 del
módulo JBIG2 heredado y 83 contratos públicos JBIG2. JBG-07/JBG-08
siguen parciales. La biblioteca completa pasa 6984/6987 pruebas
(3 ignoradas); Clippy con `-D warnings`, formato y `git diff --check`
pasan. No se hizo commit parcial.

### Continuación 2026-11-23 — flags de diccionario de patrones

El parser público de `PatternDictFlags` valida los bits reservados,
HDTEMPLATE=0 cuando HDMMR=1 y dimensiones de patrón positivas según
T.88 §7.4.4.1. Dos tests antiguos de flags se ajustaron para usar
patrones 1×1 válidos. Pasan 26 pruebas focales, 58 pruebas del JBIG2
heredado y 83 contratos públicos; Clippy, formato y `git diff --check`
pasan. JBG-08 sigue parcial. No se hizo commit parcial.

### Continuación 2026-11-23 — grid sin bitplanes con un solo patrón

Con HNUMPATS=1, HBPP=0: la ruta halftone acotada dibuja ahora el
patrón directamente en cada celda y deja de reservar los buffers de
planos, índices y máscara. Un test RED exigió Allocation 129/128
para una página 1×1, frente a los 519 bytes antes requeridos. Un
fixture 4×1 con patrón MMR 2×1 repetido produce bitmap nativo `50`
y samples PDF `af` en Poppler 24.02.0; `qpdf --check` pasa. El
presupuesto Work sigue cubriendo recorrido, skip y composición.
JBG-07/JBG-14 permanecen parciales. Pasan 84 contratos públicos
JBIG2 y 6985 pruebas de biblioteca con `compression` (3 ignoradas),
Clippy, formato, validación JSON y `git diff --check`. No se hizo
commit parcial.

### Continuación 2026-11-23 — máscara HSKIP solo cuando se usa

La ruta acotada asigna ahora la máscara HSKIP únicamente si
HENABLESKIP=1. Un test RED fijó el límite Allocation de 544/543
para dos patrones MMR en grid 1×1; antes hacían falta 673 bytes.
Los 13 tests focales de halftone y los 84 contratos públicos JBIG2
pasan, también los casos aritméticos con skip. JBG-07/JBG-14
permanecen parciales. La biblioteca completa pasa 6985 pruebas
con `compression` (3 ignoradas); Clippy con `-D warnings`, formato
y `git diff --check` pasan. No se hizo commit parcial.

### Continuación 2026-11-23 — esquinas de referencia en texto heredado

La comparación con T.88 §7.4.3.1.1 descubrió que la ruta heredada de
regiones de texto interpretaba REFCORNER como 0=TOPLEFT, 1=TOPRIGHT,
2=BOTTOMLEFT, 3=BOTTOMRIGHT, mientras la codificación normativa es
0=BOTTOMLEFT, 1=TOPLEFT, 2=BOTTOMRIGHT, 3=TOPRIGHT. Además restaba el ancho
y alto completos y pasaba los ejes transpuestos en orden invertido. Cuatro
pruebas de colocación fallaron en RED; ahora comprueban las cuatro esquinas,
la diferencia de ancho/alto menos uno y un caso transpuesto. Pasan en GREEN,
junto con 6989 pruebas de biblioteca (3 ignoradas), formato y
`git diff --check`. La ruta acotada ya usaba el valor normativo TOPLEFT=1;
esta corrección no cierra por sí sola las variantes pendientes de texto ni
demuestra conformidad de la ruta heredada completa. No se hizo commit parcial.

### Continuación 2026-11-23 — cuatro esquinas Huffman contra dos oráculos

Un contrato público deriva del segmento 3 del subset Huffman de Annex H las
cuatro variantes de REFCORNER, cambiando únicamente los bits 4–5 del byte
61. Los flags son big endian (`0c09`): el byte 60 es el alto y modificarlo
cambia `SBDSOFFSET`, no REFCORNER. La primera mutación usó ese byte por
error; sus conclusiones sobre REFCORNER se retiraron y los cuatro hashes
se conservaron en un contrato de `SBDSOFFSET`, con offsets 3/7/11/15
coincidentes entre `jbig2dec`, Poppler y la ruta acotada. Con el byte correcto,
`jbig2dec` 0.20 y Poppler 24.02.0 coinciden en los 448 bytes de cada
bitmap. Los SHA-256 están registrados en la auditoría y pasan en
`huffman_text_reference_corners_match_jbig2dec_and_poppler`. La ruta acotada
produce las cuatro variantes; las parejas 0/2 y 1/3 generan el mismo
bitmap porque T.88 compensa el adelanto de CURS para esquinas derechas
con el desplazamiento del punto de referencia. El vector añade evidencia
diferencial JBG-05. JBG-05
continúa parcial por las demás variantes exigidas. No se hizo commit parcial.

### Continuación 2026-11-23 — esquinas Huffman transpuestas

El contrato público activa TRANSPOSED en el segmento 3 del subset Huffman
de Annex H y recorre las cuatro esquinas. La ruta acotada reproduce los
cuatro resultados de `jbig2dec` 0.20 al cambiar el bit 6 del byte 61.
Poppler 24.02.0 discrepa en los cuatro casos y advierte sintaxis inválida
en las esquinas 1/3; no es un oráculo positivo para estas variantes.
Los cuatro resultados se agrupan en dos bitmaps por la compensación
normativa de CURS en las esquinas superior/inferior. La auditoría conserva
los hashes y la discrepancia. JBG-05 sigue parcial por strips, tablas y
otras combinaciones. No se hizo commit parcial.

### Continuación 2026-11-23 — SBDSOFFSET firmado

El contrato Huffman de Annex H extiende SBDSOFFSET a −16, −8, −1 y 0.
La ruta acotada coincide en 448 bytes con `jbig2dec` 0.20 para los cuatro;
Poppler 24.02.0 coincide en −16, −1 y 0, pero difiere en cinco bytes
para −8. La auditoría conserva los SHA-256 y señala que −8 no tiene
consenso diferencial. Las igualdades entre parejas de REFCORNER se
explican ahora por la actualización normativa de CURS, no por recorte.
JBG-05 sigue parcial. No se hizo commit parcial.

### Continuación 2026-11-23 — tamaños de strip y CURT Huffman

El subset `huffman-export-first` se recodificó para LOGSBSTRIPS=0/1/2/3
y CURT=0/1/2/3. Cada stream actualiza el ancho de CURT en bits y la longitud
del segmento; mutar solo el flag desalineaba la entropía y los dos decoders
externos advertían errores. `jbig2dec` 0.20 y Poppler 24.02.0 aceptan
los cuatro streams recodificados y coinciden en las seis filas de 6 bits.
La ruta acotada reproduce sus 24 bytes esperados en el contrato público
`huffman_text_strip_sizes_and_within_strip_offsets_match_two_oracles`.
JBG-05 sigue parcial por strips con varias instancias, transposición con
CURT no nulo y otras variantes. No se hizo commit parcial.

### Continuación 2026-11-23 — dos instancias y cambio de strip

Un texto Huffman derivado de `huffman-export-first` tiene ahora tres
instancias en una región 12×12: dos comparten el primer strip de cuatro
filas con CURT=0/1 y DS=1; la tercera llega tras DS=OOB y DT=1.
El bitstream `00 00 a4 00 08` y la longitud del segmento se construyen
en el contrato público. `jbig2dec` 0.20 y Poppler 24.02.0 coinciden en
los 24 bytes del bitmap; `qpdf --check` acepta el PDF derivado. El test
`huffman_text_multiple_instances_cross_strip_boundary_match_two_oracles`
reproduce esos bytes. JBG-05 sigue parcial por transposición con CURT
no nulo, otros operadores y tablas. No se hizo commit parcial.

### Continuación 2026-11-23 — texto transpuesto con CURT y varios strips

El mismo stream Huffman de tres instancias activa ahora TRANSPOSED.
`jbig2dec` 0.20 y Poppler 24.02.0 coinciden, sin advertencias, en el
bitmap 12×12 de 24 bytes (`ff00 8880 8880 8880 ff00 8800 8800 8800
7800 4400 4400 4400`). La ruta acotada reproduce los bytes exactos;
`qpdf --check` acepta el PDF temporal. El contrato ya comprueba ambas
orientaciones, CURT no nulo y el salto de strip. JBG-05 sigue parcial
por otros operadores, tablas y combinaciones. No se hizo commit parcial.

### Continuación 2026-11-23 — operadores internos de texto Huffman

El vector 12×12 de tres instancias se derivó con SBCOMBOP=OR/AND/XOR/XNOR
en ambas orientaciones. `jbig2dec` 0.20 y Poppler 24.02.0 coinciden en
los ocho bitmaps de 24 bytes, sin avisos; el contrato público conserva
sus SHA-256 y la ruta acotada los reproduce. AND deja el bitmap a cero;
XOR y XNOR ejercitan el solapamiento entre símbolos. JBG-05 sigue
parcial por tablas, píxel predeterminado y variantes aritméticas.
No se hizo commit parcial.

### Continuación 2026-11-23 — píxel inicial de texto Huffman

La matriz de tres instancias y cuatro operadores se amplió a
SBDEFPIXEL=1, manteniendo las dos orientaciones. `jbig2dec` 0.20 y
Poppler 24.02.0 coinciden en los ocho bitmaps de 12×12 sin avisos;
la ruta acotada reproduce los ocho SHA-256 y conserva a cero los bits
de relleno de cada fila. JBG-05 sigue parcial por otras tablas,
regiones aritméticas y refinamiento más amplio. No se hizo commit parcial.

### Continuación 2026-11-23 — selección estándar FS/DS/DT

El texto Huffman de tres instancias se recodificó para las 18
combinaciones de FS=B.6/B.7, DS=B.8/B.9/B.10 y DT=B.11/B.12/B.13.
Cada variante codifica FS=0, DS=1, OOB y DT=1 con su tabla y actualiza
los selectores y la longitud del segmento. `jbig2dec` 0.20 y Poppler
24.02.0 aceptan todas sin avisos y producen el mismo bitmap 12×12;
la ruta acotada coincide en los 24 bytes. JBG-05 permanece parcial
por rangos de valores, roles de refinamiento y ruta aritmética.
No se hizo commit parcial.

### Continuación 2026-11-23 — tablas de deltas de refinamiento

El fixture `refinement-negative-delta-0` se recodificó con las 16
selecciones B.14/B.15 de RDW/RDH/RDX/RDY, conservando los valores
−1/1/−1/1 y los bytes aritméticos de refinamiento. Poppler 24.02.0
acepta los 16 PDF sin avisos y entrega el mismo bitmap 10×10;
`huffman_text_refinement_delta_selectors_match_poppler_pixels` pasa
con la ruta acotada. `jbig2dec` 0.20 rechaza ya el fixture base por
`unpopulated huffman table entry`, por lo que esta evidencia depende
de un solo oráculo externo y no cierra JBG-05. No se hizo commit parcial.

### Continuación 2026-11-23 — refinamiento aritmético con dos oráculos

La referencia original `annex-h-refinement` sí pasa en `jbig2dec` 0.20
y Poppler 24.02.0. Sus flags de texto se derivaron para
SBCOMBOP=OR/AND/XOR/XNOR y SBDEFPIXEL=0/1: ambos decodificadores
coinciden en los ocho bitmaps de 37×8, sin avisos, y la ruta acotada
reproduce sus SHA-256 y el padding de fila. El segmento contiene cuatro
instancias, una refinada. La variante sintética de dos símbolos tampoco
resolvió el rechazo de `jbig2dec` al otro fixture; no se afirma una causa
concreta. JBG-05 sigue parcial. No se hizo commit parcial.

### Continuación 2026-11-23 — esquinas del texto aritmético refinado

El segmento refinado original de Annex H se derivó para las cuatro
esquinas REFCORNER con y sin TRANSPOSED. `jbig2dec` 0.20 y la ruta
acotada coinciden en los ocho bitmaps 37×8. Poppler 24.02.0 coincide
solo en los cuatro no transpuestos; con TRANSPOSED extrae una imagen
vacía y advierte sintaxis de combinación inválida en dos esquinas.
El contrato conserva los hashes de `jbig2dec` y la auditoría separa
los casos con y sin consenso diferencial. JBG-05 sigue parcial.
No se hizo commit parcial.

### Continuación 2026-11-23 — prefijos y polaridad CCITT de libtiff

El corpus de 150 strips independientes de libtiff ahora comprueba además
prefijos de 1, 6 y 12 filas con `EndOfBlock=false` y `BlackIs1=false`
para anchuras 1, 9 y 33, con y sin alineación cuando corresponde. La
expectativa invierte solo los píxeles de cada fila y conserva en cero los
bits de relleno del último byte. Los cortes exactos y un byte por debajo
del límite pasan para Group 3 1D, mixto y Group 4. La prueba focal pasa;
CCF-04/05 siguen parciales por las demás variantes del contrato.
No se hizo commit parcial.

### Continuación 2026-11-23 — carreras Group 3 1D de libtiff

Un generador C propio y MIT produce 206 strips libtiff Group 3 1D
de 2561×1: una primera carrera blanca o negra de longitud 1–63, y
después cada múltiplo de 64 hasta 2560. La prueba focal compara los
206 bitmaps con los píxeles fuente; pasa y la regeneración de la lista
de strips es idéntica. `provenance.json` registra licencia y hashes.
Un caso T.4 adicional cubre negro cero entre blanco 3 y blanco 5, y
una fila 2D que hace Pass sobre las transiciones duplicadas; ambas
filas resultan blancas. CCF-01 sigue parcial por verificación de las
palabras de maquillaje emitidas y más variantes de EOL/EOB. No se
hizo commit parcial.

### Continuación 2026-11-23 — palabras RTC consecutivas

T.4 §4.1.4/§4.2.4 exige seis EOL consecutivos en Group 3 1D, o
seis EOL+1 en modo mixto. La ruta acotada aceptaba ceros de relleno
entre esas palabras. Una regresión RED lo mostró para `K=0`; ahora
solo permite relleno antes del primer EOL y exige las cinco palabras
restantes exactas, incluyendo tags 1 cuando `K>0`. Pasan la regresión
para ambos modos y las 48 pruebas CCITT focales. CCF-01/02 siguen
parciales y no se hizo commit parcial.

### Continuación 2026-11-23 — flags de extensiones de comentario

T.88 §7.4.14 distingue los flags `Necessary` y `Dependent` del ID de
formato. La ruta acotada tomaba el valor completo como tipo y omitía
la validación de comentarios cuando `Dependent=1`; una regresión RED
lo confirmó. Ahora los formatos 0x20000000/02 se reconocen con ambas
combinaciones de flags. El contrato público valida comentarios de uno
y dos bytes completos e incompletos en los tres estados adicionales,
y conserva el error tipado para una extensión necesaria desconocida.
JBG-12 sigue parcial. No se hizo commit parcial.

### Continuación 2026-11-23 — perfiles embebidos fuera de orden físico

Un contrato público coloca `Page information` número 1 antes del
perfil global número 0 en los bytes de un stream embebido, y cierra la
página con el segmento número 2. La ruta acepta la página completa tras
procesar por orden lógico, conforme a T.88 §7.1 para organización
embebida. JBG-01/JBG-12 continúan parciales; no se hizo commit parcial.

### Continuación 2026-11-23 — terminación MQ finita y crecimiento de página

Se revisó `MQDecoder::new_strict` frente a los 266 casos finitos del
codificador ITU externo. El corpus incluye secuencias válidas terminadas
en un solo byte `ff`, por lo que una regla de longitud mínima de dos bytes
rechazaría entradas válidas. La prueba focal del corpus pasa. La ruta de
altura desconocida reserva la salida acumulada antes de crecer, y su prueba
de límite exacto/uno menos también pasa. La auditoría deja constancia de
estas fronteras; JBG-10/JBG-14 siguen parciales por las demás variantes.
No se hizo commit parcial.

### Continuación 2026-11-23 — EOFB opcional en MMR de tamaño conocido

T.88 §6.2.6 nota 2 permite que un bloque MMR cuyo tamaño se conoce omita
EOFB o salte los bytes restantes cuando EOFB existe. Una prueba focal
comprueba ambas formas positivas y rechaza un byte sobrante sin EOFB.
El caso pasa; JBG-03/CCF-03 continúan parciales por otras variantes y
oráculos. No se hizo commit parcial.

### Continuación 2026-11-23 — consumidor único de región intermedia

Un contrato público aplica T.88 §7.3.1 a una región genérica intermedia
tipo 36 referida por dos refinamientos tipo 40. El segundo se rechaza
con la causa de consumidor duplicado ajeno a extensiones; la cadena válida
con dos extensiones y un refinamiento sigue pasando. JBG-02/JBG-04
permanecen parciales por las demás combinaciones de referencias y
refinamiento. No se hizo commit parcial.

### Continuación 2026-11-23 — coordenadas de contexto genérico aritmético

Una regresión RED mostró que `x = u32::MAX` se convertía en `-1` al
formar el contexto y leía el píxel `(0,0)` de un bitmap pequeño desde
la plantilla normal. El contexto resultaba 64 en lugar de cero. El
muestreo amplía coordenadas a `i64`, comprueba límites y pasa para las
plantillas normal y extendida. JBG-03/JBG-14 siguen parciales por los
oráculos de páginas extremas y las demás variantes. No se hizo commit
parcial.

### Continuación 2026-11-23 — posiciones halftone fuera de rango `i32`

La composición de patrones reducía posiciones de grid calculadas en
`i64` a `i32`. `Bitmap::combine_i64` recorta ahora el solapamiento sin
esa conversión; las dos rutas de halftone lo usan. Un caso focal de
8 355 969 celdas fuera de una región 1×1, cuyo último X excede
`i32::MAX`, devuelve el bitmap blanco esperado. La composición directa
también pasa con desplazamientos extremos. JBG-07/JBG-14 continúan
parciales por los demás grids y oráculos. No se hizo commit parcial.

### Continuación 2026-11-23 — T.6 sin compresión en la API pública

El vector normativo de T.6 con salida de modo sin compresión que cruza
dos filas se añadió al contrato de `decode_stream_with_limit`: produce
`20 10` con `BlackIs1=true`, `d0 e0` con `false`, pasa con Output 2 y
falla con 1. Un probe temporal comprobó que libtiff 4.5.1 declara el
modo sin compresión no soportado; Poppler 24.02.0 rechaza el mismo
strip dentro de un PDF sintácticamente válido. Estos decodificadores
no se usan como oráculo positivo para el cruce de filas. CCF-03/05
siguen parciales; no se hizo commit parcial.

### Continuación 2026-11-23 — perfiles sin refinamiento

Las tablas F.5/F.7/F.8 de T.88 prohíben refinamiento en los perfiles
5, 7 y 8. Un contrato público RED mostró que un tipo 42 bajo perfil
global 5 producía una página válida. La ruta estricta valida ahora
los tipos 40/42/43 contra perfiles globales y de página, incluso cuando
un perfil de página llega después del segmento o se procesa en un
archivo de acceso aleatorio. La misma plantilla 1 pasa bajo perfiles
1–4. JBG-12 sigue parcial por el resto de las restricciones del anexo
F; no se hizo commit parcial.

### Continuación 2026-11-23 — restricciones de codificación genérica por perfil

Un contrato público RED mostró que MMR pasaba bajo el perfil 2 pese a
las tablas F.2–F.8. La ruta estricta guarda los flags de codificación
genérica en metadata y comprueba MMR frente a aritmética, el tamaño de
plantilla y la extensión frente a los perfiles globales y de página.
La validación alcanza perfiles de página tardíos en ambas organizaciones.
La prueba focal pasa con ejemplos MMR y aritméticos de 10 y 16 píxeles.
JBG-12 sigue parcial por las restricciones restantes del anexo F; no
se hizo commit parcial.

### Continuación 2026-11-23 — HSKIP y segmentos permitidos por perfil

Las tablas F.3–F.8 prohíben el skip mask de halftone y F.8 limita
el perfil 8 a codificación genérica. Dos contratos públicos RED
mostraron que se aceptaban un halftone con `HSKIP=1` bajo perfil 3 y
un halftone MMR sin skip bajo perfil 8. El decoder valida ambas reglas
en el segmento y cuando llega un perfil de página tardío; un caso de
acceso aleatorio cubre también el segundo orden. Pasan 100 contratos
públicos JBIG2. Quedan otras restricciones del anexo F y filas de la
matriz; no se hizo commit parcial.

### Continuación 2026-11-23 — dos stripes en perfiles 6/7/8

Un contrato público RED mostró que una página declarada striped sin
fronteras se aceptaba bajo el perfil 6. La validación al cierre de
documento exige dos stripes reales para 6/7/8, tanto con altura
conocida como con altura determinada por el último `End of stripe`.
El contrato cubre fronteras internas, frontera solo al final y perfil
de página tardío. JBG-12 sigue parcial por las demás restricciones
del anexo F; no se hizo commit parcial.

### Continuación 2026-11-23 — regiones inmediatas en perfiles 6/7

Un contrato público RED con región genérica intermedia aceptada bajo
perfil 1 mostró que los perfiles 6/7 la rechazaban por otra regla,
sin aplicar la restricción de regiones inmediatas de F.6/F.7. La
validación de cabeceras y perfiles tardíos rechaza ahora los tipos
intermedios 4/20/36/40, también en organización de acceso aleatorio.
JBG-12 continúa parcial por otras restricciones del anexo F; no se
hizo commit parcial.

### Continuación 2026-11-23 — clases de región por stripe en perfiles 6/7

Un contrato público RED aceptaba texto Huffman y genérico MMR en la
misma stripe bajo perfil 7. `PageBuffer` registra texto frente a
genérico/halftone por stripe y el cierre valida esa mezcla contra
perfiles globales y de página, incluidos los tardíos. Los contratos
aceptan las mismas regiones en stripes distintas y cubren también
texto con halftone MMR. JBG-12 sigue parcial por las restricciones
restantes y no se hizo commit parcial.

### Continuación 2026-11-23 — modo numérico de símbolos y texto

Un contrato público RED aceptaba un diccionario Huffman bajo perfil 2.
La ruta acotada valida ahora `uses_huffman` en diccionarios de símbolos
y regiones de texto frente a los perfiles 2–8 y conserva el modo en la
metadata para perfiles de página tardíos. Los fixtures Huffman pasan
bajo perfiles 4/5 y los diccionarios aritméticos bajo perfil 2; los
modos incompatibles fallan. JBG-12 sigue parcial por otras variantes
y el resto de la matriz; no se hizo commit parcial.

### Continuación 2026-11-23 — instancias de refinamiento en perfiles 6/7

Un contrato público RED aceptaba `REFAGGNINST=2` bajo perfil 7 tardío.
La ruta de diccionarios comprueba ahora el valor al decodificar si el
perfil está activo y devuelve metadata de agregación múltiple para
perfiles declarados después. El fixture Huffman de una instancia pasa
y el de dos falla en ambos órdenes. Falta corpus equivalente para
perfil 6 con codificación aritmética; JBG-12 sigue parcial y no se hizo
commit parcial.

### Continuación 2026-11-23 — rango vertical AT del perfil 8

Un contrato público RED aceptaba la plantilla genérica extendida con
un AT en `Y=−32` bajo perfil 8. La ruta registra ese dato por segmento
y exige `Y≥−31` tanto con perfil global activo como con perfil de
página tardío; `Y=−31` pasa y `Y=−32` sigue pasando bajo perfil 1.
JBG-12 y la matriz siguen parciales; no se hizo commit parcial.

### Continuación 2026-11-23 — perfiles en patrones y planos halftone

T.88 §6.7.5 y anexo C invocan el procedimiento de región genérica
para patrones y planos halftone. Un contrato público RED aceptaba
patrones MMR bajo perfil 2. Ambas rutas validan ahora MMR/aritmética
y plantilla frente a perfiles activos y tardíos. Los fixtures MMR y
aritmético comprueban rechazos bajo 2 y 4 y aceptaciones bajo 1/4.
JBG-12/JBG-07 siguen parciales por variantes adicionales; no se hizo
commit parcial.

El fixture `HSKIP` previo mezcla patrones MMR y planos aritméticos;
ahora falla antes por codificación genérica bajo los perfiles 2–7.
Un contrato separado con patrones y plano aritméticos de plantilla 1
demuestra el rechazo específico de `HSKIP` bajo perfil 3, también con
perfil tardío en organización embebida y aleatoria. La misma página
pasa bajo perfil 1.

### Continuación 2026-11-23 — plantillas de símbolos directos por perfil

T.88 §6.5.8.1 usa el procedimiento genérico para bitmaps de símbolos
sin agregación. Un contrato público RED aceptaba plantilla 0 de 16
píxeles bajo perfil 3. La validación de diccionarios aplica ahora la
regla genérica en ese caso y conserva la plantilla para perfiles
tardíos. El fixture aritmético de dos símbolos falla bajo 3 con
plantilla 0 y pasa bajo 1/2; una variante de plantilla 1 y un AT pasa
bajo 3. JBG-02/JBG-12 siguen parciales; no se hizo commit parcial.

### Continuación 2026-11-23 — refinamiento de plantilla 0 y perfiles

Un contrato RED expuso que la región de refinamiento con plantilla 0
consumía cuatro pares AT en lugar de los dos definidos por T.88
§7.4.7.3. Se corrigió la lectura y se comprobó la aceptación de un
flujo de 1×1 bajo perfiles 1/2. La restricción del anexo F para
plantilla de 10 píxeles en perfiles 3/4/6 se aplica a los procedimientos
de refinamiento de regiones, texto y símbolos, incluidos los perfiles
tardíos; el contrato cubre también organización aleatoria. Los 111
contratos públicos JBIG2 pasan. JBG-12 sigue parcial por variantes
normativas y diferenciales pendientes; no se hizo commit parcial.

### Continuación 2026-11-23 — suite completa tras la corrección de refinamiento

`cargo test -p oxidize-pdf --quiet` terminó con código 0 en el worktree
actual. La biblioteca ejecutó 7001 pruebas (6998 correctas, 3 ignoradas),
los 111 contratos públicos JBIG2 pasaron y las pruebas de integración y
documentación del paquete también terminaron sin fallos. La prueba
`complete_matrix_preserves_nested_shape_actualtext_and_sparse_mcids` tardó
121,56 s y pasó. El resultado valida regresión del paquete con sus features
predeterminadas (`compression`, `external-images`); no demuestra por sí solo
las filas normativas/diferenciales pendientes de la matriz. No se hizo
commit parcial.

### Continuación 2026-11-23 — oráculo de refinamiento interno de texto

El contrato público `profile_three_rejects_thirteen_pixel_text_refinement_before_numerical_coding`
compara los bitmaps completos de dos páginas de texto refinado 12×12
con sus muestras independientes de Poppler bajo perfil 1. El perfil 3
rechaza la plantilla 0 por la regla del anexo F. La variante de
plantilla 1 del corpus usa datos numéricos Huffman y se rechaza por esa
regla del perfil 3; aún falta un positivo aritmético de plantilla 1.
Pasan los 112 contratos públicos JBIG2; JBG-05/JBG-12 continúan
parciales. No se hizo commit parcial.

### Continuación 2026-11-23 — bit de plantilla sin refinamiento de texto

T.88 §7.4.3.1.1 exige `SBRTEMPLATE=0` cuando `SBREFINE=0`. Una
mutación del fixture Huffman de símbolos refinados conservaba una
región de texto válida salvo por ese bit; el decoder la aceptaba en
RED y devolvía la misma página. `process_text_region` rechaza ahora
esa cabecera antes de leer entropía. Pasan los 113 contratos públicos
JBIG2. JBG-05 sigue parcial por combinaciones de texto pendientes;
no se hizo commit parcial.

### Continuación 2026-11-23 — flags de diccionario Huffman sin agregación

T.88 §7.4.2.1.1 reserva selectores y flags de contexto cuando
`SDHUFF=1` y `SDREFAGG=0`. Un contrato público parte de un
diccionario Huffman válido que exporta símbolos y cambia de forma
aislada `SDHUFFAGGINST`, `Bitmap coding context used` y el selector
reservado `SDHUFFDH=2`. Los tres casos se rechazan. El segundo fallaba
en RED con un error indirecto de contexto faltante; la ruta valida
ahora los flags antes de buscar contextos retenidos y devuelve el
error estructural. Pasan 114 contratos públicos JBIG2. JBG-06 sigue
parcial por variantes de símbolos y oráculos restantes; no se hizo
commit parcial.

### Continuación 2026-11-23 — sonda de texto aritmético bajo perfil 3

Se probó en `/tmp` una variante de `annex-h-refinement-page.jb2` que
ponía `SDRTEMPLATE=1` en su diccionario aritmético local y quitaba los
cuatro bytes AT de plantilla 0. La estructura PDF pasó `qpdf --check`,
pero `pdfimages`/Poppler informó `NULL bitmap in readTextRegion` y
`readSymbolDictSeg reports syntax error`. Cambiar solo la cabecera no
recodifica la entropía del símbolo; esa variante no es un oráculo
positivo y no se incorporó al repositorio. Para cerrar este caso se
necesita un bloque aritmético de plantilla 1 generado y validado
independientemente.

### Continuación 2026-11-23 — configuración sin `compression`

`cargo test -p oxidize-pdf --no-default-features --lib --quiet` terminó
con nueve fallos. Uno era el contrato #882 de cadena CCITT→Flate, que
requiere `compression`; los otros ocho pertenecen a pruebas de
extracción, lectura o escritura fuera de #882. Se condicionó ese
contrato y una prueba Flate de filtros a la feature. Después,
`cargo test -p oxidize-pdf --no-default-features --lib --no-run --quiet`
compiló sin advertencias, los 13 tests `bounded_ccitt` disponibles sin
la feature pasaron y los 94 tests de filtros con features
predeterminadas pasaron. La suite completa sin features no se repitió
tras el cambio y no se declara verde; la suite completa con features
predeterminadas sigue teniendo el resultado previo a esta modificación
de tests. No se hizo commit parcial.

### Continuación 2026-11-23 — sonda con codificador TT6

El software de muestra T.88 admite `-sym -Param -Template 1` y emite
un diccionario aritmético de plantilla 1. Una copia temporal del TT6
modificado se reparó para retener el diccionario y referirlo desde
el texto; Poppler aceptó el diccionario aislado al completar su
terminación MQ, pero el texto dio `invalid width/height`. También se
probó el diccionario con el texto refinado del anexo H; Poppler dejó
la página en blanco e informó bytes sobrantes. Ningún resultado
demuestra un positivo de perfil 3. Las copias siguen en `/tmp`, sin
fixture ni commit. La sonda siguiente necesitaba un flujo aritmético
completo que un decodificador independiente procesara sin error y
contrastar sus píxeles antes de ampliar el contrato público.

### Continuación 2026-11-23 — positivo de texto refinado bajo perfil 3

La comparación con el diccionario original del anexo H mostró que sus
símbolos exportados miden 6×6, 6×6 y 14×6. Los bitmaps propios de la
sonda alteraban los contextos del texto aritmético, aunque Poppler
produjera un raster. Se transcribieron los tres bitmaps ya presentes en
el fixture Annex H y se recodificaron con plantilla genérica 1 usando
el encoder de muestra T.88 en `/tmp`; el generador del repositorio
conserva el diccionario, completa su terminación MQ y verifica que
Poppler procese el PDF sin diagnósticos. El contrato público nuevo
decodifica la página de 37×8 bajo perfil 3 y compara los 40 bytes con
Poppler. La prueba focal pasa. Quedan abiertas las demás variantes de
JBG-05/JBG-12 y el cierre global de #882; no se hizo commit parcial.

### Continuación 2026-11-23 — transposición de texto refinado

La bandera `SBTTRANSPOSED` en la región original de 37×8 produjo
`Invalid JBIG2 combine` en Poppler, así que no se tomó como oráculo.
Al ampliar página y región a 37×37, Poppler extrajo 185 bytes sin
diagnósticos. El generador creó la página, el PDF y las muestras; el
contrato público compara bajo perfil 3 los 185 bytes de la ruta acotada
con Poppler y pasa. JBG-05 sigue parcial por las otras variantes de
colocación y codificación. No se hizo commit parcial.

### Continuación 2026-11-23 — esquina de texto refinado

En la página 37×8 no transpuesta se cambió `SBREFCORNER=1` a 0.
Poppler 24.02.0 extrajo un raster distinto sin diagnósticos; la ruta
acotada coincide byte a byte bajo perfil 3. El generador incorpora
página, PDF y muestras para la nueva variante. JBG-05 conserva otras
esquinas, operadores, strips y tablas pendientes; no se hizo commit
parcial.

## Secuencia de cierre obligatoria — 2026-11-23

Esta sección rige #882 al reanudarlo. La fuente de los requisitos es
`docs/reports/2026-11-19-issue-882-test-contract.md`; la evidencia actual
y sus límites están en `docs/reports/2026-11-19-issue-882-coverage-audit.md`.
Los tests aprobados y los commits no sustituyen el cierre de un criterio.

**Regla:** solo hay un criterio activo: el primer ID de la tabla que no esté
demostrado. No se cambia ni se empieza otro hasta completar todos sus casos,
oráculos y regresión pertinente. Un bloqueo se investiga y registra dentro
del criterio actual; no autoriza saltarlo. Cambiar el orden o el alcance
requiere decisión explícita del usuario y actualización de esta lista y de
Vibeduck. Los commits de avance pueden hacerse por incrementos coherentes,
incluidas las eliminaciones presentes.

Las dependencias indicadas son funcionales; **cada fila depende además de
la anterior** por la regla de avance. `Pendiente` significa que la evidencia
actual no demuestra el contrato completo, aunque existan implementación y
pruebas parciales. Para marcar `Demostrado` se anotarán aquí los casos, el
oráculo, los hashes aplicables y la ejecución sobre el estado actual. Un
contraejemplo posterior reabre la fila afectada antes de continuar.

| Orden | ID | Dependencia funcional | Estado y brecha/bloqueo conocido | Evidencia de cierre |
|---:|---|---|---|---|
| 1 | CCF-01 | Ninguna | Demostrado el 2026-11-23; ver las cinco filas de evidencia siguientes. | 206 strips libtiff con inventario de palabras, seis strips compuestos, vector T.4 de negro cero, RTC/EOL/filas/fill y 51 pruebas focales verdes. |
| 2 | JBG-01 | Ninguna | Demostrado el 2026-11-23; ver las cinco filas de evidencia siguientes. | Organizaciones y flags, cabeceras normativas, retención, longitudes determinadas/indeterminadas y píxeles `jbig2dec`. |
| 3 | JBG-02 | JBG-01 | Demostrado el 2026-11-24; ver las cinco filas de evidencia siguientes. | Referencias válidas/inválidas de §7.3.1, límites de numeración y errores exactos. |
| 4 | JBG-09 | JBG-01/02 | Demostrado el 2026-11-24; ver las cinco filas de evidencia siguientes. | 498 vectores normativos, tipo 53, escapes y referencias inválidas. |
| 5 | JBG-10 | JBG-01/02/09 | Demostrado el 2026-11-29; ver las cinco filas de evidencia siguientes. | Annex A/E, reset/persistencia, predicción y truncamiento con oráculo. |
| 6 | CCF-02 | CCF-01/JBG-10 | Demostrado el 2026-11-29; ver las cinco filas de evidencia siguientes. | Pass/H/V, K, errores de fila y píxeles frente a decoder independiente. |
| 7 | CCF-03 | CCF-02 | Demostrado el 2026-11-29; ver las cuatro filas de evidencia siguientes. | Pass/H/V, EOFB exacto, filas y cruce T.6 frente a decodificador separado de tabla 4. |
| 8 | CCF-04 | CCF-01/02/03 | Demostrado el 2026-11-29; ver las cuatro filas de evidencia siguientes. | Ocho defaults/tipos/rangos, recuperación, referencia 2D, RTC/alineación y EOD; 59 pruebas internas y 18 públicas focales verdes. |
| 9 | CCF-05 | CCF-01/02/03/04 | Demostrado el 2026-11-29; ver las cuatro filas de evidencia siguientes. | Fronteras exactas de entrada, scratch, output, trabajo y recuperación; dimensiones máximas y EOD. |
| 10 | CCF-06 | CCF-01/02/03/04/05 | Demostrado el 2026-11-29; ver las tres filas de evidencia siguientes. | Filtro único, cadenas y órdenes, parámetros por índice/referencia, polaridad, límites y raster Poppler. |
| 11 | JBG-03 | JBG-01/02/10, CCF-03 | Cerrado: plantillas, AT, TP, MMR, dimensiones y terminación con oráculos y límites por ruta. | Plantillas 0–3/extendida, MMR/MQ, límites y raster por variante. |
| 12 | JBG-08 | JBG-03 | Cerrado: MMR/MQ 0–3, geometrías, conteos, separación y límites por ruta. | MMR/MQ 0–3, collective split, GRAYMAX y overflow; cada patrón exacto. |
| 13 | JBG-07 | JBG-03/08 | Cerrado: planos, HSKIP, geometrías, operadores, referencias y límites por ruta. | MMR/MQ y geometrías con raster normativo; resolver discrepancias externas. |
| 14 | JBG-06 | JBG-03/09/10 | Cerrado: las cuatro filas de evidencia inferiores están demostradas. | Cada bitmap y orden exportado, referencias/conteos/errores y oráculos reproducibles. |
| 15 | JBG-04 | JBG-03/10 | Cerrado: las cuatro filas de evidencia inferiores están demostradas; 151 pruebas públicas de #882 verdes. | Tipos 40/42/43, plantillas, TPGRON, geometrías y raster externo. |
| 16 | JBG-05 | JBG-04/06/09/10 | Cerrado: las cinco filas de evidencia inferiores, incluidos rasters externos, errores y límites por tipos 4/6/7. | Tipos 4/6/7, aritmética/Huffman, OOB, refinamiento, colocación y errores. |
| 17 | JBG-11 | JBG-03/04/05/07 | Cerrado: las seis filas inferiores demostradas; página, multipágina, stripes, composición y cierres con rasters y límites. | Page info primero, multipágina, composición, EOS/EOP/EOF y píxeles exactos. |
| 18 | JBG-13 | JBG-01/02/11 | Cerrado: las cuatro filas inferiores demuestran orden, referencias, globals compartidos, filtros, errores y rasters externos. | Streams embebidos, globals compartidos, DecodeParms, errores y renderer externo. |
| 19 | JBG-12 | JBG-03/05/07/11 | Cerrado: cinco filas de evidencia demostradas; oráculo RGBA independiente para seis regiones, 199 contratos públicos y 149 pruebas internas JBIG2 verdes. | Perfiles, comentarios, paletas y composición con norma y diferencial. |
| 20 | JBG-14 | JBG-03–13 | Cerrado: seis filas inferiores; entrada, salida, asignación, trabajo y metadatos exactos/uno menos en once rutas; 202 contratos públicos y 149 pruebas internas JBIG2 verdes. | Exacto/uno menos de input/output/allocation/work, segmentos, símbolos y contextos. |
| 21 | JBG-15 | JBG-01–14 | Cerrado: seis filas inferiores; prefijos y errores tipados, tolerancias delimitadas y ausencia de éxito parcial; 203 contratos públicos y 149 pruebas internas JBIG2 verdes. | Truncamientos tipados y solo reparaciones normativas; nunca éxito parcial. |
| 22 | API-03 | CCF-01–06 | Cerrado: tres filas inferiores; filtro público Group 3/4, límite exacto, stride y polaridad con oráculos `fax`/libtiff; 120 pruebas CCITT verdes. | CCITT público con límite exacto, stride/polaridad y raster externo. |
| 23 | API-01 | JBG-01–15 | Cerrado: `pdf_bounded_jbig2_decodes_annex_h_without_page_end_marker` devuelve exactamente los 448 bytes PDF del oráculo Annex H con límite 448. | Página JBIG2 completa, límite exacto y bytes esperados. |
| 24 | API-02 | API-01 | Cerrado: el mismo stream Annex H falla con límite 447 mediante `StreamDecodeError` que identifica `Output`; 203 contratos públicos JBIG2 verdes. | Mismo stream con límite uno menos falla antes de excederlo. |
| 25 | API-04 | CCF-06, JBG-13 | Cerrado: cadenas ASCIIHex→JBIG2 y Flate→JBIG2 con globals compartidos, raster Poppler y límites exactos 84/83 y 86/85; presupuesto único verificado en despacho. | Cadena de filtros en orden PDF con presupuesto único. |
| 26 | API-05 | API-04 | Cerrado: Filter nombre/array, DecodeParms directos/indirectos, errores tipados de formas inválidas y ciclos; 204 contratos públicos JBIG2 verdes. | DecodeParms nombre/array/indirectos, ciclos y tipos inválidos. |
| 27 | API-06 | JBG-13, API-05 | Cerrado: dos imágenes comparten globals indirectos, filtros indirectos resueltos, y Input combinado exacto/uno menos sin doble cargo en ambas páginas. | Globals indirectos válidos, compartidos y limitados una sola vez. |
| 28 | API-07 | API-06 | Cerrado: globals ausentes, corruptos, mal tipados, cíclicos y sobre límite dan error tipado; después del fallo, la imagen válida se decodifica sin contaminación. | Globals ausentes/malformados/sobre límite dan error tipado, sin salida parcial. |
| 29 | API-08 | CCF-05, JBG-14 | Cerrado: dimensiones extremas, segmentos/referencias y scratch A/W/O fallan por recurso correcto antes de reservar memoria; 120 pruebas CCITT y 204 contratos JBIG2 verdes. | Recursos excedidos antes de asignar en dimensiones, segmentos, referencias y scratch. |
| 30 | API-09 | JBG-15, API-08 | Cerrado: prefijos truncados, campos reservados y segmentos inválidos producen errores tipados; solo se aceptan recuperación CCITT y tolerancias JBIG2 permitidas; 120 pruebas CCITT y 204 contratos JBIG2 verdes. | Entrada truncada/malformada/reservada y recuperación autorizada registrada. |
| 31 | API-10 | API-09 | Cerrado: stream vacío, prefijo truncado, EOP sin Page Information y cabecera sin página devuelven error tipado en codec y filtro público; sin salida `[0]` ni píxeles anteriores. | Sin página completa se devuelve error, nunca `[0]` sintético. |

**Puerta final:** los 31 criterios están cerrados y conciliados con la matriz.
La suite completa del paquete con features predeterminadas, formato y Clippy
de todos los objetivos pasaron sobre el estado de cierre. La ejecución global
sin features predeterminadas reproduce ocho fallos preexistentes ajenos a #882
por pruebas que esperan Flate sin `compression`; los tests focales de CCITT y
JBIG2 sí pasan en esa configuración. Ver evidencia y límite de alcance al final.

### CCF-01: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia requerida para cerrarlo |
|---|---|---|
| Tablas T.4 blancas y negras: terminales 0–63 y maquillaje 64–2560 | Demostrado: inventario de palabras realmente emitidas en 206 strips libtiff con píxeles exactos para terminales blancos 0–63, negros 1–63 y maquillaje de ambos colores 64–2560; negro cero tiene un vector T.4 con referencia 2D. | Ninguno. |
| Carreras cero, terminal + maquillaje, maquillaje múltiple y alternancia | Demostrado: seis strips libtiff de 8193 píxeles, el vector de negro cero y 60 strips Group 3 1D de 12 filas con patrones alternos (dentro del corpus de 150 strips). El generador nuevo coteja TIFFReadEncodedStrip con los píxeles fuente. | Ninguno. |
| EOL y RTC/EOB | Demostrado: EOL opcional/obligatorio, seis EOL RTC consecutivos, RTC truncado, rechazo de relleno intermedio y EOB que prevalece sobre Rows; `group3_1d_termination_obeys_eob_rows_and_final_fill` y `group3_rtc_requires_consecutive_eol_words_after_initial_fill`. | Ninguno. |
| Alineación y número de filas | Demostrado: alineación con/sin EOL, relleno válido/inválido, filas conocidas y desconocidas, parada por Rows y prefijos libtiff de 1/6/12 filas. | Ninguno. |
| Bits finales | Demostrado: relleno cero tras la última fila sin EOB, rechazo de bit no cero que iniciaría otra fila, rechazo de RTC truncado y terminación en RTC aun si el byte terminal contiene bits posteriores al marcador. [T.4 §4.1.4](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.4-200307-I%21%21PDF-E&lang=e&type=items) define RTC como fin de transmisión de imagen; [PDF 1.7 §3.3.5](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf) define EndOfBlock como terminación que prevalece sobre Rows. | Ninguno. |

La regresión sobre este estado pasó: `cargo test -p oxidize-pdf --lib
ccitt_bounded::tests` (51/51), `cargo test -p oxidize-pdf --lib
bounded_ccitt` (14/14), `cargo fmt --all -- --check` y `git diff --check`.
El fixture compuesto se regeneró dos veces idéntico (`cmp`): SHA-256 del
generador `0393ca04ea14268fba9f60b6275d357fb3b3079f0fff8b2967ac167bd9f6212e`
y del fixture `0c0c4d2f7f2a013493dc935c66ccad4606e3a613fdec71812e63fbabf9b2643b`.
La suite completa sigue reservada para la puerta final. JBG-01 fue el
criterio activado después de este cierre.

### JBG-01: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia requerida para cerrarlo |
|---|---|---|
| Cabecera de archivo y organizaciones standalone | Demostrado: las 16 combinaciones de bits definidos 0–3 decodifican una página en organización secuencial/aleatoria y con recuento conocido/desconocido; se rechazan flags reservados, recuentos falsos, números descendentes y EOF ausente, mal asociado, con cuerpo o seguido de datos. Todo prefijo incompleto falla. Los archivos de dos páginas coinciden con `jbig2dec`. | Ninguno. |
| Cabeceras de segmento: referencias cortas/largas y anchuras | Demostrado: recuentos cortos 0–4, formas reservadas 5/6, largos 5/7/8/15/16/17 con fronteras exactas de bytes de retención, anchuras 1/2/4 en 256/65536, asociación 1/4, prefijos truncados y [ejemplo 1 de T.88 §7.2.8](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) campo por campo. Un archivo largo de siete referencias coincide píxel a píxel con `jbig2dec` 0.20. El fallo de ese oráculo en 5/6 y 8–14 referencias se acota con los vectores estructurales normativos; no se usa su rechazo como evidencia contra el parser. | Ninguno. |
| Asociación de página y retención | Demostrado: asociación global/página 0/1/2, tamaño 1/4 bytes, referencias entre páginas válidas/inválidas, retención inmediata y liberación que impide el segundo uso en ambas organizaciones. El diccionario global compartido conserva el raster de `jbig2dec` en dos páginas; la retención diferida solo vive hasta las extensiones adjuntas. | Ninguno. |
| Longitudes y fronteras de payload | Demostrado: longitudes determinadas exactas y ±1, todos los prefijos aleatorios incompletos, rechazo de indeterminadas en acceso aleatorio, indeterminadas MMR/aritméticas válidas en secuencial y embebido, y cada corte de marcador/recuento de filas. `segment_body` deja intacto el siguiente segmento; `jbig2dec` 0.20 coincide en los 448 bytes de píxeles por fixture MMR/aritmético (hashes en `indeterminate-*.json`). | Ninguno. |
| Organización embebida y oráculo integral | Demostrado: la primera página del corpus independiente de dos páginas conserva su raster en doce órdenes físicos de tres/cuatro segmentos, con y sin referencia global situada después en los bytes; el procesamiento lógico sigue el número de segmento. Un vector de refinamiento anterior físicamente a su referencia también decodifica. | Ninguno. |

Regresión sobre el estado de cierre: `cargo test -p oxidize-pdf --lib
jbig2::header::tests` (8/8), `cargo test -p oxidize-pdf --lib
jbig2::bounded::tests` (59/59) y `cargo test -p oxidize-pdf --test
issue_882_jbig2_contracts` (122/122). La suite completa sigue reservada
para la puerta final. El siguiente criterio activo es JBG-02.

### JBG-02: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia requerida para cerrarlo |
|---|---|---|
| Referencia previa, inexistente, futura y número duplicado | Demostrado: `two_pages_reuse_a_retained_global_pattern_in_both_organizations` acepta la referencia global retenida y rechaza referencia liberada, tipo ajeno, autorreferencia y futura en secuencial/aleatorio. `embedded_physical_orders_preserve_independent_two_page_sample_pixels` acepta seis permutaciones físicas y rechaza esos tres errores según orden lógico. `maximum_segment_number_and_four_byte_reference_do_not_wrap` distingue segmento previo inexistente, propio y futuro en ambas organizaciones. `standalone_random_access_headers_and_data_parts_follow_annex_d` rechaza número duplicado. | Ninguno. |
| Tipos y cantidades de T.88 §7.3.1 | Demostrado: `segment_reference_type_matrix_matches_section_7_3_1` ejercita tipos 0, 4/6/7, 16, 20/22/23, 36/38/39, 40/42/43, 48–54 y 62; incluye 4/5 tablas para diccionario, 8/9 para texto, cero/uno/dos en halftone y refinamiento, tipos prohibidos y tipos reservados. El contrato público rechaza tipo prohibido antes del raster. | Ninguno; el contenido de cada familia tiene sus propios criterios JBG-03–08. |
| Asociación de página y uso único de región intermedia | Demostrado: `page_associations_and_single_intermediate_user_match_section_7_3` cubre global/propia/cruzada, asociaciones obligatorias y segundo usuario; `segment_reference_type_and_page_rules_are_enforced` y `generic_refinement_segments_decode_against_the_page_buffer` ejercitan el flujo público, incluida excepción de extensiones sin consumir la región. | Ninguno. |
| Anchura y límite del número de segmento | Demostrado: las pruebas de cabecera de JBG-01 cubren anchuras 1/2/4 en 256/65536; `maximum_segment_number_and_four_byte_reference_do_not_wrap` decodifica `u32::MAX` como segmento EOF, una referencia válida de cuatro bytes y cuatro referencias inválidas sin wrap en secuencial y aleatorio. | Ninguno. |
| Oráculo y regresión | Demostrado: la [norma ITU-T T.88 §7.3.1 y §7.2.2](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) fundamenta tipos, cantidades, orden y anchuras. Los rasters válidos con patrón global retenido coinciden con `jbig2dec` 0.20; el vector `u32::MAX` usa el oráculo estructural normativo porque ese decodificador trata dicho valor como centinela. Regresión: 59/59 pruebas internas `jbig2::bounded::tests` y 123/123 contratos públicos `issue_882_jbig2_contracts`. | Ninguno. |

JBG-02 queda cerrado con estas cinco filas. El siguiente criterio activo es
JBG-09; la suite completa permanece reservada para la puerta final.

### JBG-09: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia requerida para cerrarlo |
|---|---|---|
| Tablas estándar B.1–B.15 | Demostrado: `annex-b-huffman.json`, extraído directamente de T.88, enumera 15 tablas, 184 filas y 498 vectores, incluidos extremos, puntos medios, OOB y 80 valores fuera del dominio signed32. `annex_b_all_standard_rows_match_normative_vectors` verifica valor y número exacto de bits consumidos para cada vector. | Ninguno. |
| Prefijos, escapes y códigos inválidos | Demostrado: todos los prefijos/offsets truncados fallan; los escapes inferior/superior y OOB se decodifican; se comprueban códigos canónicos de hasta 255 bits. Las tablas estándar tienen árbol completo. `incomplete_custom_prefix_tree_rejects_unused_code` distingue las tres palabras asignadas de la cuarta palabra completa inválida. | Ninguno. |
| Segmento tipo 53 | Demostrado: `annex_b4_encoded_example_matches_standard_b1_vectors` reproduce el ejemplo normativo; `custom_headers_lengths_and_budgets_are_checked` y `custom_flag_widths_and_signed_bounds_follow_annex_b2` cubren flags, cotas, longitudes, sobrematriculación y presupuesto. `public_embedded_validates_annex_b_code_table_segments` comprueba B.4, cada truncamiento y flags reservados por la API pública. | Ninguno. |
| Referencias y selectores de tablas personalizadas | Demostrado: `all_eight_text_roles_follow_normative_reference_order`, `dictionary_roles_and_constraints_follow_clause_74216` e `invalid_reference_count_oob_and_reserved_selectors_fail` cubren orden, ausencia, exceso, OOB y selectores reservados. `custom_text_tables_follow_reference_order_and_render_independent_pixel`, `custom_dictionary_tables_decode_independent_collective_bitmap` y `custom_refinement_tables_match_independent_pixels_for_both_templates` comprueban uso real, orden de referencias y píxeles. | Ninguno. |
| Oráculos y cierre | Demostrado: [ITU-T T.88 Annex B/§7.4.13](https://www.itu.int/rec/T-REC-T.88-201808-I/en) y el manifiesto con hash de texto normativo sirven de oráculo para enteros; los fixtures públicos conservan rasters independientes de Poppler/`jbig2dec`. Regresión del estado final: 17/17 pruebas focales `huffman_bounded` y 123/123 contratos públicos `issue_882_jbig2_contracts`. | Ninguno. |

JBG-09 queda cerrado con estas cinco filas. El siguiente criterio activo es
JBG-10; la suite completa permanece reservada para la puerta final.

### JBG-10: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia requerida para cerrarlo |
|---|---|---|
| Estados y transiciones MQ de T.88 Annex E | Demostrado: `all_mq_probability_states_match_external_itu_transitions` contrasta 188 casos externos (47 estados × 2 MPS × 2 vías); H.2 verifica 256 decisiones, rutas normal/estricta y byte stuffing. Los contratos públicos de región genérica, texto y diccionario ejercitan esas transiciones en segmentos reales con rasters independientes. | Ninguno. |
| Enteros IA, OOB e IAID de Annex A | Demostrado: `annex_a_checked_integer_decoder_preserves_full_magnitude` recorre los seis rangos, signo, OOB y límites; `annex_a_iaid_matches_independent_context_paths` verifica 1/3/9/25 bits, extremos, repetición de símbolos y terminación exacta. Anchura 0, >32 y almacén insuficiente no consumen datos; `arithmetic_iaex_exports_multiple_referred_symbols_in_order` y los contratos de texto/diccionario prueban su integración pública. | Ninguno. |
| Reseteo y persistencia de contextos | Demostrado: `symbol_dictionary_reuses_only_retained_bitmap_contexts` y `symbol_dictionary_reuses_retained_refinement_contexts` comparan salida con y sin SDCONTEXTUSED, exigen SDCONTEXTRETAINED en el origen y rechazan contextos incompatibles. Los enteros de Annex A retienen sus contextos entre valores del mismo flujo y los decodificadores de texto/diccionario crean almacenes separados. | Ninguno. |
| Predicción y terminación finita | Demostrado: 266 casos MQ finitos del encoder ITU y H.2 pasan; ningún corte anterior al flush reproduce H.2 completo. `arithmetic_generic_typical_prediction_matches_independent_encoder_pixels` contrasta ocho filas TPGD con el BMP de entrada, rechaza desactivar la predicción, cubre cada corte anterior a `FF`, acepta flush finito y `FF AC`. `generic_refinement_segments_decode_against_the_page_buffer` cubre TPGRON. | Ninguno; geometrías, plantillas y variaciones de cada región se cierran en JBG-03/04. |
| Oráculo y regresión | Demostrado: [T.88 Annex A/E](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items), 188 trazas de transición y 266 bloques finitos del encoder ITU, H.2, vectores IA/IAID independientes, y BMP TPGD de `jbig2enc` 0.29. La limitación del software de muestra ITU para TPGD queda acotada abajo; sus TT3/TT4/TT5/TT7 no se usan como oráculo de exportación IAEX. Regresión final: 40/40 pruebas `mq_coder`, 124/124 contratos públicos, `cargo fmt --all -- --check` y `git diff --check`. | Ninguno. |

JBG-10 queda cerrado con estas cinco filas. El siguiente criterio activo es
CCF-02; la suite completa permanece reservada para la puerta final.

Intento de oráculo TPGD (2026-11-24): el ejecutable de muestra ITU 2018 codificó
el BMP `Sym000.bmp` (5×8, plantilla 3, TPGDON=1), pero su archivo declaró
un operador de región distinto del valor por defecto sin habilitar el override
de página. Corregido solo ese flag en memoria, el bloque aritmético real,
tras los dos bytes de AT `(3,-1)`, es `FF 7F 00`: carece de la terminación
exigida por [T.88 Annex E.2.9](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items).
Se verificó el rechazo por ambas causas y se descartó el vector original;
no se relaja la validación para aceptarlo. Sustituir solo el último `00` por
`FF` o `FF AC` permitió decodificar, pero produjo filas
`00 58 58 F8 F8 78 78 80`, distintas del BMP de entrada
`F0 88 88 88 F0 80 80 80`. El propio decodificador de muestra produjo
`00 58 58 00 00 B0 B0 00` sobre el archivo original. Ninguna de esas
salidas sirve como oráculo positivo de predicción típica; hace falta otro
vector conforme e independiente.

Oráculo TPGD conforme: `jbig2enc` 0.29 (`jbig2 -d Sym000.bmp`) produjo
`arithmetic-tpgd-jbig2enc.jb2` (SHA-256
`549c0e68966f9fe5c101033a98099e34093499f6ed9408c1b1e71d79c`)
desde el BMP de muestra ITU (SHA-256
`1c5b1e3f67a9eee42d860ebcb5669ba3c4741c1783479d571c3909cbb768395f`).
El codificador escribió EOF asociado a página 1; el contrato verifica el
rechazo original y corrige solo ese byte a asociación 0. El bloque MQ
`08 2E 04 D7 FF AC` y TPGDON permanecen intactos. La ruta pública entrega
las ocho filas del BMP; desactivar TPGDON cambia la salida, los cinco
cortes anteriores a `FF` fallan y el flush finito sin `AC` reproduce los
mismos píxeles. Esta evidencia sustituye el intento descartado anterior.

### CCF-02: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia requerida para cerrarlo |
|---|---|---|
| Modos pass, horizontal y vertical ±0–3 | Demostrado: `group3_2d_all_vertical_offsets_move_both_reference_edges` contrasta los siete códigos T.4 con dos transiciones desplazadas y píxeles exactos; `group3_2d_pass_skips_the_reference_black_run` verifica pass y V(0); `group3_mixed_accepts_optional_eol_when_end_of_line_is_false` cubre horizontal. Los 60 strips Group 3 2D del corpus libtiff añaden cambios de referencia, anchura, alineación y patrones variados. | Ninguno. |
| Mezcla 1D/2D y `K` positivo | Demostrado: `group3_2d_matches_libtiff_mixed_rows` compara ocho filas de libtiff con `K=1/2/4/8/i64::MAX`; la ruta pública repite `K=4/i64::MAX`. El lector usa la misma vía etiquetada para todo `K>0`; `group3_2d_first_row_and_run_lengths_are_checked` exige primera fila 1D, y se rechazan selector reservado y marcador inesperado. | Ninguno. |
| EOL/EOB y frontera de fila | Demostrado: `group3_end_of_block_uses_six_eol_tag_words_for_mixed_mode`, `group3_rtc_requires_consecutive_eol_words_after_initial_fill` y los tests de EOL opcional/fill cubren marcadores y alineación. `group3_2d_rejects_vertical_and_horizontal_runs_past_columns` comprueba sobrepaso, y `group3_uncompressed_exit_at_row_end_resets_next_row_color` prueba el comienzo blanco de la fila siguiente. El corpus libtiff de ocho filas comprueba cierre antes de cada EOL. | Ninguno. |
| Extensión T.4 sin compresión | Demostrado: `group3_2d_uncompressed_extension_decodes_t4_exit_codes` usa entrada, salida, selector reservado y patrón que cruza fila según tablas 4/5; `group3_uncompressed_exit_at_row_end_resets_next_row_color` verifica salida exacta; `uncompressed_rows_match_independent_tiff_encoder` contrasta cuatro filas de OxiArc. | Ninguno. |
| Oráculo y regresión | Demostrado: [T.4 (07/2003), tablas 4/5](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.4-200307-I%21%21PDF-E&lang=e&type=items) para palabras normativas; libtiff 4.5.1 aporta 60 strips mixtos independientes y OxiArc 0.4.2 aporta el modo sin compresión. `bounded_ccitt_group3_mixed_rows_match_independent_encoder_in_public_filter` verifica los ocho bytes por filtro PDF con límite exacto/uno menos. Regresión final: 54/54 `ccitt_bounded::tests`, prueba pública focal, formato y diff. | Ninguno. |

CCF-02 queda cerrado con estas cinco filas. El siguiente criterio activo es
CCF-03; la suite completa permanece reservada para la puerta final.

### CCF-03: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia pendiente |
|---|---|---|
| Pass, horizontal, vertical y filas de referencia | Demostrado: `group4_matches_independent_encoder_and_decoder_for_row_patterns` cubre explícitamente pass, horizontal, vertical ±0–3 y referencias sucesivas; `group4_matches_independent_fax_across_widths_and_changing_rows` contrasta doce filas en 138 anchuras y ambas polaridades. `group3_and_group4_match_libtiff_across_widths_and_row_patterns` añade 30 strips T.6 independientes. `bounded_ccitt_group4_normative_modes_match_independent_fax_vectors` compara los once vectores por el filtro PDF con `K=-1/i64::MIN`, ambas polaridades y límite exacto/uno menos. | Ninguno. |
| EOFB, relleno y fin de fila | Demostrado: [T.6 §2.4.1.1–2](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items) fija dos palabras de 12 bits y relleno cero después. `group4_eofb_is_exact_at_every_bit_alignment_and_never_pads_a_row` comprueba ocho alineaciones, los 24 prefijos truncados, límite exacto/uno menos y relleno no nulo. `bounded_ccitt_group4_row_termination_does_not_copy_or_pad_input` comprueba `EndOfBlock=false` con `Rows=1/2/0`, EOD temprano sin fila ficticia, salida decodificada distinta del byte comprimido y rechazo de código truncado/EOFB ausente. | Ninguno. |
| Filas blancas, negras y mixtas | Demostrado: los once vectores `fax` abarcan blanco, negro, alternancia, patrones mixtos y cambios de referencia; su raster fuente coincide con el decodificador independiente. La prueba del filtro PDF calcula cada byte desde los intervalos negros del manifiesto y repite ambas polaridades; los 30 strips libtiff amplían las anchuras. | Ninguno. |
| Extensión T.6 sin compresión y cruce de filas | Demostrado: [T.6 §2.3.1/tabla 4](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items) define los códigos y la concatenación de píxeles entre filas. `generate_ccitt_t6_uncompressed_oracle.py` interpreta esas palabras sobre un raster plano, independiente del estado de filas del decoder de producción, y congela 14 vectores con los seis patrones, las cinco longitudes de salida y ambos tags; tres rasters de cruce tienen comprobación manual. `bounded_ccitt_group4_cross_rows_match_separate_t6_table_decoder` verifica cada raster por el filtro PDF y el límite exacto/uno menos. `group4_uncompressed_cross_rows_match_independent_t6_table_encoder` contrasta además 36 flujos producidos desde píxeles fuente en nueve anchuras. El oráculo separó un defecto real: el EOL opcional consumía media palabra EOFB al continuar el código sin compresión; ahora se omite ese sondeo durante la continuación. Regresión: 56/56 pruebas CCITT, 5/5 públicas Group 4, formato y diff. | Ninguno. |

El decodificador separado de tabla 4 está en
`oxidize-pdf-core/tests/fixtures/issue882/generate_ccitt_t6_uncompressed_oracle.py`
(SHA-256 `2325e007896091cecbf4bdf6b317e287c7e0d4f71776dbadf3ac7656a9d387f3`);
el manifiesto generado `ccitt-t6-uncompressed-oracle.json` tiene SHA-256
`0fe65230bbc4f37dfa8717cb7b0b69246bee09541e64d45070e1e1c1b014dbe7`.
Su alcance es el modo sin compresión de T.6; los modos básicos se contrastan
por separado con `fax` y libtiff. La auditoría negativa de libtiff 4.5.1,
Poppler 24.02.0, OxideAV, OxiArc 0.4.2 y Ghostscript 10.02.1 se conserva
arriba como límite de esos lectores, no como oráculo positivo.

CCF-03 queda cerrado con estas cuatro filas. El siguiente criterio activo es
CCF-04; la suite completa permanece reservada para la puerta final.

### CCF-04: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia pendiente |
|---|---|---|
| Ocho parámetros: valores válidos, ausentes, tipos y rangos | Demostrado: `pdf_decode_params_defaults_match_explicit_values` comprueba los ocho defaults sobre una fila T.4 de 1728 píxeles y la ausencia de cada clave. `pdf_decode_params_reject_wrong_types_and_out_of_range_values` rechaza tres tipos incorrectos por clave, dimensiones fuera de `u32`/cero y recuperación negativa. Las pruebas previas cubren `K` positivo, cero y negativo (incluidos extremos `i64`), ambas polaridades y booleanos activos. Los enteros `K` carecen de rango numérico prohibido; los booleanos solo admiten dos valores. La ruta pública rechaza `K` de tipo erróneo. | Ninguno. |
| Recuperación acotada y sustitución | Demostrado: `damaged_group3_row_reuses_previous_good_row`, `first_and_consecutive_damaged_rows_use_white_recovery` y `damaged_row_recovery_requires_group3_eol` cubren límite 0/1/2, primera fila blanca, fila anterior válida, `K<0` y ausencia de EOL/marcador de resincronización. `bounded_ccitt_public_filter_recovers_damaged_row_with_exact_limit` contrasta `ff ff 00` del strip PDF con límite exacto/uno menos; libtiff confirma por separado la primera y tercera filas, y PDF Reference define la sustitución intermedia. Poppler no aplica dicha sustitución y no se usa como oráculo positivo. | Ninguno. |
| Referencia 2D, EOL alineado y RTC tras daño | Demostrado: `recovered_mixed_row_preserves_reference_through_aligned_eol_and_rtc` combina recuperación, referencia negra en la siguiente fila 2D, EOL alineados, RTC mixto y `Rows=1` sobrepasado por EOB. Las pruebas separadas comprueban RTC 1D/mixto, truncamiento, EOL desalineado y resincronización. La prueba integrada detectó un vector inicialmente desalineado: el decoder lo rechazó y, al corregir los cuatro bits de relleno faltantes, produjo las tres filas exactas. | Ninguno. |
| EOD, `Rows=0` y relleno de alineación | Demostrado: `declared_rows_do_not_preallocate_rows_after_early_eod`, `unknown_rows_without_end_marker_stop_at_input_end`, `unknown_rows_honor_encoded_byte_alignment_between_rows` y la ruta pública de terminación Group 4 exigen bytes exactos, fin temprano y relleno cero. La alineación también se prueba con EOL explícito y ausente. | Ninguno. |

CCF-04 queda cerrado con estas cuatro filas. Regresión final: 59/59 pruebas
`ccitt_bounded::tests` y 18/18 pruebas públicas `bounded_ccitt_`; formato y
`git diff --check`. El siguiente criterio activo es CCF-05; la suite completa
permanece reservada para la puerta final.

### CCF-05: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia pendiente |
|---|---|---|
| Dimensiones, stride y producto altura×fila | Demostrado: `maximum_dimensions_reject_before_geometric_allocation` rechaza `Columns=Rows=u32::MAX` con presupuesto bajo antes de reservar el producto; `scratch_bytes` usa operaciones comprobadas y la salida se construye por filas. `budgeted_group4_allows_wide_row_when_caller_limits_permit` prueba anchura 500 000 con presupuesto exacto; `group4_accepts_more_than_65535_rows_within_output_budget` supera la frontera de 16 bits. `declared_rows_do_not_preallocate_rows_after_early_eod` usa ahora `Rows=u32::MAX` y solo asigna las filas presentes. | Ninguno. |
| Presupuesto de entrada, scratch y salida | Demostrado: `budgeted_ccitt_input_limit_is_exact` acepta un byte con límite uno y lo rechaza con límite cero. `budgeted_group4_allows_wide_row_when_caller_limits_permit` comprueba scratch, output, asignación y trabajo con límite exacto y uno menos, y el límite heredado de la ruta sin presupuesto. `damaged_group3_row_reuses_previous_good_row` comprueba scratch de recuperación en 99/98 bytes y salida en 3/2. | Ninguno. |
| EOB, EOD y trabajo real | Demostrado: `group4_end_marker_overrides_rows_in_allocation_budget` y `group4_budget_charges_actual_output_growth_before_eofb` prueban que EOB prevalece sobre `Rows` y que dos filas se cobran en vez del máximo permitido. `declared_rows_do_not_preallocate_rows_after_early_eod` acepta EOD temprano con `Rows=u32::MAX` y presupuesto de una fila. `final_zero_fill_does_not_charge_a_phantom_row` fija el trabajo en 8 bits de entrada más 8 píxeles. | Ninguno. |
| Entrada agotada y recuperación dañada | Demostrado: los tests de EOFB truncado, filas 1D/2D y `unknown_rows_without_end_marker_stop_at_input_end` rechazan agotamiento o marcador incompleto. `damaged_row_recovery_requires_group3_eol` rechaza daño sin marcador de resincronización. `damaged_group3_row_reuses_previous_good_row` contabiliza 64 bits de entrada, 24 píxeles y 26 bits de búsqueda: trabajo 114 pasa y 113 falla. | Ninguno. |

CCF-05 queda cerrado con estas cuatro filas. Regresión final: 61/61 pruebas
`ccitt_bounded::tests` y 18/18 pruebas públicas `bounded_ccitt_`; formato y
`git diff --check`. El siguiente criterio activo es CCF-06; la suite completa
permanece reservada para la puerta final.

### CCF-06: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia pendiente |
|---|---|---|
| Filtro único, cadena y orden PDF | Demostrado: las pruebas públicas de Group 3/4 ejercen CCITT único; `bounded_ccitt_run_length_chain_uses_third_filter_parameters`, `bounded_ccitt_flate_and_asciihex_chains_keep_filter_order_and_parameters`, `bounded_ccitt_ascii85_and_lzw_chains_keep_filter_order_and_output_limit` y `bounded_lzw_predictor_before_ccitt_uses_its_own_decode_parameters` cubren los pares ASCIIHex/RunLength, Flate/ASCIIHex, ASCII85/LZW y LZW/predictor. Ambos órdenes de cada pareja usan bytes intermedios distintos y producen el mismo raster esperado. | Ninguno. |
| `DecodeParms` por índice y referencia | Demostrado: `validate_bounded_decode_params` rechaza arrays con longitud/tipo erróneos y un diccionario único para varios filtros; las cadenas prueban CCITT en índice 1/2 y fallan al mover sus parámetros. `ccitt_decode_parms_resolve_indirect_scalar_values` pasa por `PdfDocument` con `Columns` y `EndOfBlock` indirectos, límite exacto/uno menos, y rechaza ciclo/tipo erróneo. La ruta de bytes directa exige parámetros resueltos. | Ninguno. |
| Polaridad, packing, presupuesto y raster externo | Demostrado: `bounded_ccitt_filter_chain_preserves_non_aligned_pixels_and_polarity` compara cinco píxeles de fuente `fax` en ambas polaridades (`a8`/`50`); los contratos de cadenas comprueban el límite de salida de cada etapa intermedia y presupuesto compartido. `provenance.json` conserva el PDF LZW/predictor (SHA-256 `3973a1d727beb2282c7d63ffcdf151127d10131fa220b44c39ea8f51ac3a036c`) y el PNG Poppler (SHA-256 `9d7322715dd87d32f164fafb546f534621774d1b07b559723b975289b004c27f`): raster PDF `ff`, LZW `00 98`, predictor `98`; `qpdf --check` acepta el PDF. Las dos cadenas ASCII85/LZW también coinciden con el raster Poppler. Regresión focal: 120/120 tests `ccitt`, formato y `git diff --check`. | Ninguno. |

CCF-06 queda cerrado con estas tres filas. El siguiente criterio activo es
JBG-03; la suite completa permanece reservada para la puerta final.

### JBG-03: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia pendiente / bloqueo |
|---|---|---|
| Plantillas aritméticas 0–3 y AT ordinarios | Demostrado: el corpus externo [Power JBIG-2](https://nico.github.io/power-jbig2-tests/) aporta streams del mismo BMP fuente de 1728×2339 para plantillas 0–3, AT no nominal y TPGDON. `power_jbig2_generic_modes_match_source_bitmap` compara dimensiones, 505 224 bytes y SHA-256 del raster nativo decodificado por `decode_file` con el BMP fuente top-down (`8a84537ddb942c80525f17222b91a64810e61285fab298979284ba283979edd6`). Los streams originales y hashes están en `provenance.json`; solo se normalizan en memoria dos asociaciones de página de cabeceras de 1999, sin tocar la carga comprimida. | Ninguno. |
| Plantilla extendida y capacidad standalone | Demostrado: `itu_extended_generic_with_twelve_adaptive_pixels_matches_source_bmp` decodifica un stream de región genérica pura del codificador de referencia ITU T.88 (08/2018), con los doce pares AT de `jbig2_Param7.ini`, y compara los 448 bytes de una imagen 64×56 con el SHA-256 del BMP fuente (`975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4`). El decoder ITU reconstruye el mismo BMP. La prueba repara en memoria tres campos de cabecera/framing omitidos por el codificador de muestra, sin cambiar la carga MQ. `extended_template_indeterminate_region_uses_all_twelve_at_pixels` cubre longitud indeterminada/flags ilegales y `standalone_extended_template_requires_file_capability_bit` exige la capacidad. Fuente y hashes en `provenance.json`. | Ninguno. |
| Predicción típica encendida/apagada | Demostrado: `arithmetic_generic_typical_prediction_matches_independent_encoder_pixels` compara ocho filas del BMP fuente con `jbig2enc`, demuestra que apagar TPGD cambia el resultado y prueba cortes del flush MQ. El corpus Power JBIG-2 confirma por separado la misma imagen con TPGDON activo (`042_8`) e inactivo (`042_1`), con cambios entre filas y raster fuente independiente. | Ninguno. |
| MMR, dimensiones y terminación de filas | Demostrado: `042_3.jb2` del corpus Power JBIG-2 decodifica 1728×2339 píxeles MMR con el mismo SHA-256 que el BMP fuente (505 224 bytes). `known_length_generic_mmr_accepts_optional_eofb` y `known_length_generic_mmr_rejects_trailing_non_eofb_data` distinguen EOFB, relleno y bytes sobrantes; `indeterminate_generic_regions_decode_actual_rows_and_preserve_next_segment`, `indeterminate_marker_and_row_count_have_exact_byte_boundaries`, `indeterminate_generic_framing_rejects_invalid_boundaries` y los casos de cero filas verifican la terminación y el contador de filas en MMR/MQ. `arithmetic_generic_typical_prediction_matches_independent_encoder_pixels` comprueba cada corte previo al flush finito, `FF AC` y rechazo de bytes posteriores al marcador. `arithmetic_primitive_has_no_fixed_65535_axis_limit` verifica ambos ejes a 70 000; `generic_primitive_rejects_zero_axes_and_unbounded_pixel_count` cubre dimensiones nulas y producto extremo. `arithmetic_primitive_charges_its_own_pixels`, `arithmetic_primitive_reserves_contexts_and_bitmap_at_exact_boundary`, `jbig2_mmr_charges_encoded_input_work` y `mmr_primitive_accounts_for_wide_transition_tables` prueban límites exacto/uno menos por ruta; `budgeted_jbig2_mmr_region_allows_wide_row` ejercita ancho 500 000 en la API pública. El MMR comparte el decoder T.6 ya cerrado en CCF-03. | Ninguno; los límites globales de input/output y familias restantes se verifican en JBG-14. |

JBG-03 queda cerrado: las cuatro filas tienen oráculo y pruebas verdes. Regresión
focal: 13/13 contratos públicos con `generic`, 9/9 pruebas primitivas y 4/4
casos de longitud indeterminada; formato y `git diff --check` pasan. JBG-08
es el siguiente criterio de la secuencia. La suite completa permanece reservada
para la puerta final.

### JBG-08: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia pendiente / bloqueo |
|---|---|---|
| Aritmética, plantillas 0–3 | Demostrado: `annex_h_pattern_dictionary_templates_match_two_decoders` contrasta cuatro rasters de página; `annex_h_arithmetic_templates_match_each_pattern_from_two_decoders` comprueba los 64 bitmaps individuales, píxel a píxel, contra PBM de Poppler 24.02.0 y jbig2dec 0.20. El generador reproduce una matriz 16×1 de índices Gray con planos MMR libtiff; los rasters, hashes y procedencia están en `provenance.json`. | Ninguno. |
| MMR y separación del bitmap colectivo | Demostrado: `libtiff_mmr_collective_bitmap_splits_into_sixteen_patterns` comprueba cada píxel de 16 patrones 4×4 contra la fórmula fuente; `libtiff_mmr_collective_bitmap_splits_three_rectangular_patterns` contrasta por separado tres patrones 2×3 (blanco, negro y diagonal) con el bitmap fuente, incluidas filas que cambian entre patrones. `three_rectangular_patterns_render_non_power_of_two_indices` verifica además el raster de página externo. | Ninguno. |
| GRAYMAX, dimensiones y desbordamientos | Demostrado: los diccionarios probados abarcan 1, 2, 3, 16 y 65 536 patrones (`GRAYMAX` 0, 1, 2, 15 y 65 535); `pattern_count_above_16_bits_is_limited_by_resources` y `maximum_graymax_is_a_resource_case` rechazan exceso de trabajo y `u32::MAX`. `pattern_dictionary_accepts_maximum_width_and_height` comprueba 255×255; las flags rechazan cero, y 1×1, 2×3 y 4×4 verifican dimensiones mínimas, rectangulares y no alineadas a byte. | Ninguno. |
| Terminación y presupuestos | Demostrado: `libtiff_mmr_pattern_dictionary_matches_two_decoders` prueba EOFB opcional y trailer; `annex_h_pattern_dictionary_requires_exact_mq_termination` acepta `FF` y `FF AC`, rechaza corte previo y byte posterior. `pattern_dictionary_charges_collective_bitmap_split_work` y `arithmetic_pattern_dictionary_charges_collective_decode_and_split_work` verifican trabajo exacto/uno menos para MMR/MQ; `pattern_dictionary_reserves_each_bitmap_at_exact_allocation_boundary` verifica memoria exacta/uno menos para ambos. | Ninguno; los presupuestos globales de otras familias pertenecen a JBG-14. |

JBG-08 queda cerrado. Regresión focal: 22/22 pruebas del módulo acotado,
9/9 contratos públicos de patrones, cuatro PDFs aceptados por `qpdf --check`,
PBM idénticos entre Poppler y jbig2dec para las cuatro plantillas, formato y
`git diff --check`. JBG-07 es el siguiente criterio activo; la suite completa
permanece reservada para la puerta final.

### JBG-07: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia pendiente / bloqueo |
|---|---|---|
| Planos MMR y aritméticos | Demostrado: los contratos públicos libtiff cubren uno, dos, tres y cuatro planos MMR, dos filas, Gray/XOR e índices no potencia de dos. `four_mmr_halftone_planes_render_all_sixteen_arithmetic_patterns` compara cuatro páginas 64×4 con PBM idénticos entre Poppler y jbig2dec; selecciona cada índice 0–15. Annex H cubre plantillas aritméticas 0–3, y `arithmetic_halftone_skip_two_planes_selects_third_pattern` cubre dos planos aritméticos. `empty_halftone_grid_requires_exact_plane_termination_and_work` verifica cero celdas, EOFB obligatorio, marcador MQ, bytes extra y trabajo 25/26; las rutas con celdas rechazan bytes después del último plano y cortes aritméticos. | Ninguno. |
| HENABLESKIP y geometría | Demostrado: hay raster externos para grids desplazados, rotados y fraccionarios, skip vacío, skip parcial de uno y dos planos y skip completo. `fractional_rotated_skip_decodes_only_the_visible_cell` fija las cuatro posiciones de una rejilla 2×2 con origen (-128,-128), vector (256,128) y solo una decisión MQ visible. Los casos `arithmetic_halftone_skip_mixed_grid_matches_jbig2dec_and_t88` y `arithmetic_halftone_skip_two_planes_selects_third_pattern` coinciden con T.88 §6.6.5.1 y jbig2dec. La divergencia de Poppler 24.02.0 queda atribuida a su cálculo de HSKIP sin escala, documentado arriba y en `provenance.json`; no es un oráculo positivo para esos casos. | Ninguno; los límites cuantitativos de recursos figuran en la última fila. |
| Píxel inicial, operadores y tipos 20/22/23 | Demostrado: `annex_h_halftone_composition_variants_match_poppler_pixels` cubre operadores e inicial 1 en mosaico, y tipo 22. `overlapping_halftone_patterns_obey_all_combination_truth_tables` y `overlapping_halftone_operators_match_poppler_pixels` comprueban los diez pares de operador e inicial con dos patrones 1×1 superpuestos, elegidos por un plano libtiff [0,1]. Diez PDF pasan `qpdf --check`; Poppler coincide con las tablas de verdad T.88 y con bounded. jbig2dec discrepa solo en XOR/XNOR con inicial 1, identificado como divergencia externa; su salida no se usa como oráculo positivo para esos dos casos. `intermediate_halftone_is_consumed_by_immediate_refinement` prueba tipo 20 con Poppler, y los casos base y superpuestos ejercitan tipo 23. Los hashes y el generador están en `provenance.json`. | Ninguno. |
| Referencias y límites | Demostrado: `halftone_region_rejects_non_pattern_and_missing_references` prueba en la API pública un segmento previo de tipo incorrecto y una referencia inexistente; JBG-02 valida tipos y cantidades estructurales. `annex_h_halftone_region_matches_poppler_pixels_and_output_limit` fija Output 447/448. `mmr_halftone_charges_transition_tables_without_mq_contexts`, `mmr_halftone_charges_encoded_input_and_plane_merge_work`, `fully_skipped_arithmetic_halftone_needs_no_plane_buffers`, `skipped_halftone_grid_charges_mask_and_render_scans`, `empty_halftone_grid_requires_exact_plane_termination_and_work` y `single_pattern_grid_charges_each_overlapping_placement_and_rejects_huge_grid` verifican límites exacto/uno menos de memoria y trabajo por ruta, escaneo de rejilla y composición; una rejilla `u32::MAX`×`u32::MAX` se rechaza antes de iterar. | Ninguno; el inventario global de límites JBIG2 corresponde a JBG-14. |

JBG-07 queda cerrado con las cuatro filas demostradas. La divergencia de
Poppler en HENABLESKIP y la de jbig2dec en XOR/XNOR con píxel inicial 1 están
acotadas por casos que coinciden con T.88 y el otro decodificador externo;
no se copiaron sus resultados discrepantes. Regresión focal: 29/29 contratos
públicos de halftone, 26/26 pruebas del módulo acotado, diez PDF aceptados
por `qpdf --check`, formato, JSON de procedencia y `git diff --check`.
JBG-06 es el siguiente criterio activo. La suite completa permanece
reservada para la puerta final.

### JBG-06: verificaciones necesarias para cerrar el criterio activo

| Caso del contrato | Estado actual | Evidencia pendiente / bloqueo |
|---|---|---|
| Aritmética, clases de altura y símbolos nuevos | Cerrado: `independent_arithmetic_symbols_keep_each_bitmap_and_export_order` decodifica los diccionarios del encoder ITU con dos símbolos nuevos 1×1 y dos clases de altura (1×1, 1×2), comprueba sus bytes y orden, y las páginas se contrastan con Poppler. `itu_arithmetic_template_one_symbols_match_source_and_poppler` verifica tres símbolos nuevos de 6×6, 6×6 y 14×6 del encoder ITU con plantilla 1 y AT=(3,−1), bitmaps fuente y posiciones visibles en Poppler. `annex_h_arithmetic_template_two_symbols_match_poppler` verifica dos símbolos 6×6 de Annex H con plantilla 2 y AT=(2,−1). `arithmetic_template_three_exports_two_independent_bitmaps` y `arithmetic_template_three_symbols_render_independently` verifican plantilla 3, AT=(2,−1), dos bitmaps 1×1 y las páginas Poppler; su MQ solo usa contexto cero. La plantilla 0 usa cuatro AT y los demás una; todos pasan por `arithmetic_bitmap`, cuya interpretación de plantillas y AT quedó cerrada en JBG-03. Los contextos retenidos se prueban por mutación; los conteos aritméticos 1, 2 y 3 tienen oráculos directos. | Ninguno. |
| Huffman, bitmap colectivo y tamaños | Cerrado: `custom_dictionary_tables_decode_independent_collective_bitmap`, `custom_dictionary_bitmap_size_decodes_independent_mmr` y `huffman_symbol_mmr_bmsize_distinguishes_eofb_from_trailing_bytes` contrastan raster externos y delimitación; `huffman_symbol_dictionary_rejects_trailing_segment_bytes` cubre cierre. `annex_h_huffman_symbols_keep_each_bitmap_and_import_order` decodifica los tres símbolos de Annex H (5×8, 6×6, 6×6) y los compara byte a byte con muestras Poppler individuales. `custom_huffman_collective_bitmap_matches_raw_and_mmr_oracles` decodifica directamente las variantes de bytes directos y MMR con tablas custom: el bitmap colectivo 10|0100 se separa en símbolos 2×1 y 4×1, exportados en orden, con strip MMR generado por libtiff y páginas de cada símbolo contrastadas con Poppler (`huffman_raw_collective_bitmap_splits_two_distinct_symbols`, `huffman_mmr_collective_bitmap_splits_two_distinct_symbols`). `custom_huffman_height_classes_keep_individual_bitmaps` y `huffman_raw_dictionary_advances_height_classes` comprueban dos clases de altura en un diccionario (2×1 y 2×2), bitmaps individuales y páginas Poppler. `huffman_dictionary_rejects_invalid_collective_geometry_and_sizes` muta únicamente límites de las tablas custom y verifica alturas 0/>65535, anchuras 0/>65535, BMSIZE negativo y bloque MMR truncado. La ruta de bytes directos prueba relleno de fila no cero; la MMR prueba EOFB y bytes sobrantes. | Ninguno. |
| Refinamiento, agregación y referencias | Cerrado: `refined_and_aggregated_huffman_symbols_match_poppler_bitmaps` decodifica directamente el símbolo fuente de Annex H y cada símbolo nuevo: refinado 6×6 con desplazamiento (0,0), refinado 6×6 con RDX=-1/RDY=1 y agregado 11×6 de dos instancias. Compara cada bitmap completo con Poppler, comprueba la referencia por identidad, el orden fuente/nuevo y la bandera de agregación; `huffman_dictionary_refinement_offsets_match_poppler` valida las dos páginas completas. `annex_h_arithmetic_refinement_symbols_match_page_crops` decodifica un diccionario aritmético con un símbolo referido y dos nuevos (6×6 y 14×6), exportación 3/3 y cada píxel contra la página Poppler. `huffman_refinement_uses_symbol_from_second_referred_dictionary` y su prueba pública importan tres símbolos desde dos diccionarios, seleccionan el ID 2 del segundo y verifican la identidad de las referencias y el bitmap refinado. `huffman_refined_dictionary_rejects_zero_instances_and_forward_symbol_id` rechaza conteo cero y símbolo aún no disponible; los perfiles de memoria baja rechazan agregación múltiple y los contextos retenidos tienen contratos separados. Los límites de ancho/alto se comprueban antes de llamar a `decode_refined_symbol`, como cubre la fila Huffman. | Ninguno. |
| Exportación y errores de conteo | Cerrado: `huffman_multi_export_keeps_referred_symbol_order`, `arithmetic_iaex_exports_multiple_referred_symbols_in_order`, `arithmetic_dictionary_exports_two_new_bitmaps_in_order` y `export_runs_preserve_selected_symbol_bitmaps_and_order` cubren selección de símbolos referidos y propios, runs alternos y orden. `huffman_refinement_uses_symbol_from_second_referred_dictionary` decodifica directamente un diccionario con tres símbolos importados y uno nuevo; B.1 runs 2,2 exportan el tercero importado y el nuevo en ese orden, y `huffman_mixed_referred_and_new_exports_match_poppler` comprueba ambos por separado. `huffman_import_dictionary_rejects_inconsistent_export_counts` y `arithmetic_import_dictionary_rejects_inconsistent_export_counts` verifican exceso, déficit y declaración mayor que los disponibles. `huffman_export_run_cannot_skip_past_available_symbols` rechaza un run B.1 de 5 sobre cuatro símbolos; `negative_and_overlong_export_runs_are_rejected` cubre además el run negativo que puede producir IAEX. `redundant_zero_runs_are_legal_when_a_later_run_finishes_the_table` prueba los ceros permitidos; `export_run_work_budget_has_an_exact_boundary` verifica éxito con dos runs y rechazo con límite de uno. `normative_u32_symbol_counts_are_limited_by_allocation_budget` y `huffman_u32_symbol_counts_are_limited_before_entropy_reads` acotan ambas rutas con conteos máximos de 32 bits. El corpus TT3 de muestra sigue excluido como oráculo positivo de IAEX porque su decoder ignora esos valores, como consta arriba. | Ninguno. |

JBG-06 queda cerrado con las cuatro filas anteriores. Regresión focal: 17/17
pruebas directas de `symbol_dict::bounded::export_tests`, 19/19 contratos
públicos filtrados por `symbol`, 20/20 por `dictionary` y 5/5 por `export_`
(con solapamiento entre filtros). Los cuatro PDF nuevos de refinamiento y
exportación pasan `qpdf --check`; sus samples Poppler y los bitmaps fuente
figuran con procedencia y hashes en `provenance.json`. El corpus TT3 no se usa
como positivo de IAEX por la divergencia ya acotada. JBG-04 pasa a ser el
único criterio activo; la suite completa permanece reservada para la puerta
final.

### JBG-04: verificaciones necesarias para cerrar el criterio activo

Se mantiene JBG-04 como único criterio activo. Las filas siguientes son casos
del mismo criterio y se cierran con bitmap exacto y prueba pública; ninguna
habilita por sí sola el paso a JBG-05.

| Caso y dependencia | Estado y evidencia actual | Pendiente para el cierre |
| --- | --- | --- |
| Aritmética §6.3: templates 0/1, AT y TPGRON; requiere MQ y regiones genéricas de JBG-03/10 | Cerrado: `generic_refinement_templates_match_poppler_twelve_by_twelve_pixels` compara raster multibit y composición de siete PDF válidos para templates 0/1 y AT1=(-2,-1), AT2=(1,0), cuyo bitmap difiere del nominal. `power_jbig2_typical_refinement_matches_original_source_bitmap` contrasta TPGRON template 0 sobre 1728×2339 píxeles con el BMP original del encoder Power JBIG-2 y jbig2dec 0.20. `power_jbig2_template_one_typical_refinement_matches_jbig2dec` contrasta la plantilla 1 sobre el mismo tamaño con jbig2dec y demuestra que desactivar TPGRON cambia el bitmap. Esta última es una derivación del flujo Power con payload aritmético intacto, no un resultado del encoder Power para plantilla 1. El orden de bits del contexto se corrigió en `refinement_bounded.rs`; generadores y hashes figuran en `provenance.json`. | Ninguno. Poppler 24.02.0 se excluye como oráculo de TPGRON: su [código](https://skia.googlesource.com/third_party/poppler/+/HEAD/poppler/JBIG2Stream.cc) aplica la predicción por píxel aunque T.88 §6.3.5.5-6 exige decidir LTP una vez por fila. |
| Referencia y geometría: página, región intermedia, ausente y dimensiones diferentes; requiere el caso aritmético anterior | Cerrado: `generic_refinement_segments_decode_against_the_page_buffer` cubre referencia de página/intermedia, posición en segunda stripe y rechazo individual de ancho, alto, X, Y y operador distintos; distingue referencia inexistente de una extensión, que tiene tipo incorrecto. `generic_refinement_shifted_and_clipped_regions_match_oracles` contrasta dos pasadas en el origen y su traslación interior para ambas plantillas, una pasada recortada por bordes y una segunda pasada que toma ese recorte de página como referencia. `generic_refinement_clipped_page_reference_matches_jbig2dec_oracle` comprueba que el recorte 6×5 más blanco exterior coincide con la referencia codificada por libtiff en MMR y que el refinamiento 12×12 coincide píxel a píxel con jbig2dec 0.20; el resultado visible se traslada al borde 24×24. Poppler 24.02.0 conserva bits previos en `REPLACE` cuando la segunda pasada desplazada termina en un límite de byte y falla en las filas blancas finales de esta referencia MMR; su salida directa no se usa como oráculo para esos píxeles. [T.88 §7.4.7.5](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) exige igual tamaño, posición y operador cuando existe una región referida; tabla 35 fija `GRREFERENCEDX/Y` a cero. Generador, bitmaps y hashes están en `provenance.json`. | Ninguno. Las dimensiones desiguales válidas del refinamiento de símbolos pertenecen a JBG-06. |
| Tipos 40/42/43, composición, stripes y lossless; requiere referencia y geometría | Cerrado: `generic_refinement_templates_match_poppler_twelve_by_twelve_pixels` compara contra Poppler las variantes de página 42, cadena 36→40→42 y lossless 36→43 para ambos templates, con 24 bytes de raster exacto por caso y la salida PDF. `generic_refinement_shifted_and_clipped_regions_match_oracles` cubre composición en posiciones interiores y bordes. `generic_refinement_two_stripes_match_poppler_pixels` contrasta 48 bytes de raster externo en dos franjas de una página de altura desconocida, para ambas plantillas. `generic_refinement_segments_decode_against_the_page_buffer` cubre usuario único de intermedia, reordenación, REPLACE y TPGRON en segunda stripe; `auxiliary_refinement_pdf_filter_matches_poppler_oracle` comprueba un bitmap de 1×1 en dos PDF. `lossless_refinement_obeys_reference_and_page_metadata_rules` rechaza operador distinto, referencia inexistente y página que prohíbe refinamientos para tipo 43. [T.88 §7.4.7](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) establece que los tres tipos comparten idéntica codificación de datos; la marca lossless no añade campos de entropía. | Ninguno. |
| Entradas inválidas y límites; requiere los tres casos anteriores | Cerrado: `generic_refinement_public_decoder_rejects_invalid_flags_geometry_and_entropy` rechaza flags reservados, ancho/alto cero, AT1 actual o futura, AT truncada, prefijos aritméticos de 0 a 6 bytes, marcador corrupto, byte sobrante y ausencia de fin de página para plantillas 0/1; acepta la terminación FLUSH de 7 bytes y la explícita `FF AC` con el mismo bitmap. `generic_refinement_public_budget_boundaries_are_enforced` verifica por la ruta pública salida de 24 bytes frente a 23, el punto exacto de transición del presupuesto Work y rechazo de una región de ancho 65 536 antes de asignar el bitmap. `refinement_dimensions_are_checked_before_allocating_pixels` prueba además los límites directos; las pruebas públicas previas rechazan referencias y operadores inválidos. | Ninguno. |

Las cuatro filas de JBG-04 están cerradas con pruebas públicas y oráculos de
bitmap exacto. El criterio se marca cerrado tras la verificación integrada;
JBG-05 es el siguiente de la lista y no comenzó antes de este cierre.

### JBG-05: verificaciones necesarias para cerrar el criterio activo

JBG-05 es el único criterio activo. Los casos siguen el orden de dependencia
de esta tabla; una prueba previa solo demuestra los píxeles y campos que
efectivamente compara. No se inicia JBG-11 hasta cerrar las cinco filas.

| Caso y dependencia | Estado y evidencia actual | Pendiente para el cierre |
| --- | --- | --- |
| Cabecera de texto y referencias: tipos 4/6/7, diccionarios, tablas y flags; requiere JBG-02/06/09 | Cerrado: `huffman_text_region_types_parse_the_same_entropy_payload` comprueba tipos 6/7 con el mismo bitmap y tipo 4 retenido como intermedio hasta que un tipo 42 lo consume; una mutación del conteo demuestra que su entropía se decodifica. `custom_text_tables_follow_reference_order_and_render_independent_pixel` verifica orden y capacidad OOB de tablas; `text_without_refinement_rejects_nonzero_refinement_template` y perfiles 3 prueban flags. `huffman_text_public_header_rejects_invalid_selector_reference_and_count` rechaza bit reservado, FS=2, tablas personalizadas FS/DS/DT ausentes, selectores de refinamiento sin SBREFINE, PageInfo como referencia, ausencia de símbolos, conteos incompatibles/máximo y cuatro truncamientos de SBNUMINSTANCES. `huffman_refined_text_rejects_reserved_delta_and_missing_size_tables` rechaza RDW/RDH/RDX/RDY=2 y RSIZE personalizada ausente. `arithmetic_text_public_header_rejects_wrong_reference_count_and_truncation` cubre PageInfo, ausencia de símbolos, conteos incompatibles/máximo y cuatro truncamientos por la ruta aritmética. Todos los rechazos son tipados. | Ninguno para cabeceras; el raster externo de composición del tipo 4 pertenece a la quinta fila de este mismo criterio. |
| Entropía Huffman: FS/DS/DT/OOB, deltas de refinamiento y tablas estándar/personalizadas; requiere cabecera y JBG-09 | Cerrado: `huffman_text_all_standard_fs_ds_dt_selectors_match_two_oracles` cubre 18 selecciones con FS=0, DS=1, OOB y DT=1; `huffman_text_signed_and_nonzero_standard_values_match_jbig2dec_pixels` contrasta con `jbig2dec` 0.20 otras 18 con FS=3, DS=-2, DT=2 y OOB, raster exacto de 24 bytes `00000000000000001e001780154015401fc017a016201620`. `huffman_text_refinement_delta_selectors_match_poppler_pixels` cubre 16 combinaciones B.14/B.15; `huffman_text_refinement_nondefault_deltas_match_poppler_pixels` contrasta con Poppler 24.02.0 cinco rasters exactos al variar RDW, RDH, RDX y RDY. JBG-09 prueba 498 vectores normativos de B.1–B.15, con rango, signo, OOB y bits consumidos. `custom_text_tables_follow_reference_order_and_render_independent_pixel` comprueba FS/DS/DT por la API pública y rechaza capacidad OOB incompatible; `custom_refinement_tables_match_independent_pixels_for_both_templates` prueba RDW/RDH/RDX/RDY/RSIZE personalizados con dos templates y raster externo; `custom_text_refinement_tables_affect_each_selected_role` demuestra efecto separado de los cuatro deltas con Poppler y rechazo tipado de RSIZE=0. `huffman_text_region_rejects_trailing_segment_bytes` rechaza byte sobrante y los 20 prefijos truncados. El contraste externo de terminación está acotado: `jbig2dec` 0.20 acepta el byte sobrante y termina con aviso, pero exit 0, ante prefijos de 18/19 bytes; por ello el rechazo estricto se fundamenta en la longitud del segmento y las reglas de consumo de T.88, mientras el raster exacto válido se contrasta externamente. | Ninguno. |
| Colocación Huffman: franjas, CURT, esquinas, transposición, SBDSOFFSET, operador y píxel inicial; requiere entropía Huffman | Cerrado: `huffman_text_multiple_instances_cross_strip_boundary_match_two_oracles` prueba tres instancias, CURT=0/1, cruce de franja, OOB, transposición, cuatro operadores y ambos píxeles iniciales con rasters externos. `huffman_text_strip_sizes_and_within_strip_offsets_match_two_oracles` cubre LOGSBSTRIPS=0/1/2/3 y desplazamientos dentro de franja; `huffman_text_reference_corners_match_jbig2dec_and_poppler` cubre las cuatro esquinas. `huffman_text_signed_sbdsoffset_matches_jbig2dec` y `huffman_text_sbdsoffset_variants_match_jbig2dec_and_poppler` cubren el rango con extremos -16/+15. `huffman_text_symbol_clipping_at_region_edges_matches_jbig2dec` compara rasters exactos al recortar símbolos por izquierda/derecha/arriba/abajo. `huffman_text_rejects_accumulated_coordinate_overflow` rechaza coordenada fuera de `i32` tras acumular FS; las pruebas públicas de cabecera rechazan discrepancias de instancias. | Ninguno. |
| Entropía aritmética y refinamiento por instancia: IAID, enteros, RI, templates/AT y geometría; requiere JBG-04/06/10 | Cerrado: `annex_h_text_trace_matches_normative_iaid_ri_and_refinement_values` reproduce [T.88 H.1](https://www.itu.int/rec/T-REC-T.88-201808-I/en): IDs 1/0/1/2 con IAID de dos bits, RI=0/0/1/0, RDW=-1, RDH=2, RDX=1, RDY=-2 y bitmap refinado 5×8; `arithmetic_refined_text_operators_and_default_match_two_oracles` y `arithmetic_refined_text_corners_and_transposition_match_jbig2dec` contrastan el raster de las cuatro instancias. Annex H usa **plantilla de refinamiento 1** (flags `8c12`); la plantilla 1 del diccionario re-encodificado en `profile_three_decodes_arithmetic_template_one_refined_text` es una propiedad adicional del diccionario, no una prueba de plantilla 0 de texto. `sample_mq_encoder_text_trace_crosses_strips_with_two_bit_iaid` y `arithmetic_text_two_strips_and_three_iaid_values_match_two_oracles` prueban dos franjas, IDs 0/1/2/1 y raster exacto SHA-256 `3da33dd2a79cb5c684ae90a60da7f400a31ef2b1377e320339d4366412156a9d` con `jbig2dec` 0.20 y Poppler 24.02.0 sin avisos. La secuencia MQ se reproduce con `encode_arithmetic_text_multistrip.cpp` y el [software oficial de T.88](https://www.itu.int/rec/T-REC-T.88-201808-I/en): ZIP SHA-256 `c9e7fc74d4792653de258be4f77c05d639ced4518dd57cc5a6ddfda541e2d181`, salida FLUSH `a97131893cff`, y marcador AC explícito. `arithmetic_text_entropy_requires_complete_mq_and_no_trailing_data` rechaza los 13 prefijos incompletos y un byte sobrante; FF solo conserva el raster, aunque Poppler avisa de lectura excesiva. `arithmetic_text_refinement_template_zero_and_adaptive_pixels_match_two_oracles` prueba plantilla 0 con AT nominal (-1,-1;-1,-1) y desplazado (-2,-1;0,0), y SHA-256 nativo `b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276` idéntico a Poppler 24.02.0 y jbig2dec 0.20, ambos sin avisos. `encode_arithmetic_text_refinement.cpp` reproduce además byte por byte Annex H.1 en plantilla 1 (`a95c8bf4c37d966a28e5768fff`), y corrige en la plantilla 0 experimental B2/B1/B0 de la fila anterior a la siguiente de referencia según T.88 Figura 12; sin esa corrección los dos oráculos fallan. `generate_arithmetic_text_refinement.py` genera los streams y PDFs diferenciales. `arithmetic_text_refinement_offsets_and_geometry_match_two_oracles` varía RDX/RDY en las plantillas 0/1 y prueba geometría refinada 7×6 (RDW=1, RDH=0) además de la 5×8 normativa; Poppler 24.02.0 y jbig2dec 0.20 coinciden sin avisos con los cuatro SHA-256 nativos (`b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276` para offset y `46c98a3b99e76939a271ceb48ff4f7239853e2d0462a1d6b5d314fc791c44beb` para 7×6). `arithmetic_text_template_zero_rejects_invalid_and_truncated_adaptive_pixels` cubre RA1 actual/futuro, 8 prefijos de cabecera, 13 prefijos MQ, flush sin AC y byte sobrante. `arithmetic_text_refinement_rejects_zero_dimensions_in_both_templates` rechaza ancho/alto cero codificados por el encoder ITU; jbig2dec 0.20 también los rechaza. `arithmetic_text_rejects_out_of_range_symbol_id_and_refinement_flag` rechaza ID=3 y RI=2 por ambas plantillas. | Ninguno. |
| Composición de tipos 4/6/7 y límites públicos; requiere las cuatro filas anteriores | Cerrado: `immediate_arithmetic_text_types_and_page_clipping_match_two_oracles` verifica tipos 6/7 en origen y en (3,2) con recorte por derecha/abajo, rasters SHA-256 `b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276` y `12d722000d59829c7e2fe9753cea8466012f2d2ccc266d9c1f2a7586dcfebb49` idénticos a Poppler 24.02.0 y jbig2dec 0.20 sin avisos. `intermediate_arithmetic_text_is_drawn_only_after_refinement_consumes_it` prueba tipo 4 retenido como referencia para tipo 42, cuyo MQ reproduce el codificador ITU en `encode_text_intermediate_refinement_copy.cpp`; ambos oráculos externos producen blanco sin consumidor y el raster normativo tras consumirlo. El decoder acotado rechaza al fin de página el buffer auxiliar sin consumidor. `arithmetic_text_types_have_exact_public_resource_boundaries` comprueba exacto/uno menos para input/output/allocation/work en tipos 4/6/7; `arithmetic_text_types_reject_instance_mismatch_and_truncation_without_partial_page` rechaza conteos 0/5 y 13 prefijos MQ en los tres tipos. `generate_arithmetic_text_composition.py` permite repetir el contraste. Pasan 171 contratos públicos JBIG2, 36 pruebas unitarias de texto, formato, Clippy con `-D warnings` y `git diff --check`. | Ninguno. |

### JBG-11: verificaciones necesarias para cerrar el criterio activo

Cerrar cada fila completa antes de comenzar la siguiente. Las pruebas existentes son
evidencia inicial, su nombre por sí solo no demuestra todos los casos de la fila.

| Caso y dependencia | Estado y evidencia actual | Pendiente para el cierre |
| --- | --- | --- |
| PageInfo: orden, flags, dimensiones, resolución, altura conocida/desconocida y valor inicial; requiere JBG-01 | Cerrado: `page_information_all_flags_preserve_resolution_and_background` prueba los 256 valores de T.88 §7.4.8.5, píxel inicial 0/1 y fondo transparente en color. `page_information_rejects_zero_dimensions_even_when_striped` detectó en RED que altura cero striped se rechazaba demasiado tarde; `bounded.rs` ahora la rechaza en PageInfo, como jbig2dec 0.20. `page_information_unknown_height_requires_striping_and_final_end_row` exige bit striped y al menos un EOS según T.88 §7.4.9; el EOS con fila final 2 produce 8×3 bytes `000000`, iguales a jbig2dec. `page_information_order_length_and_packed_dimension_boundaries` cubre asociación global prohibida, duplicado, cuerpos de 18/20 bytes, límite de anchura, resolución 0/`u32::MAX` y filas negras de 9 bits con relleno cero. `page_associated_comment_cannot_precede_page_information` rechaza segmento asociado anterior. `striped_page_without_stripe_markers_allows_zero_maximum_stripe_size` cubre altura conocida/desconocida y el tamaño máximo cero. Pasan 175 contratos públicos, 59 pruebas internas de JBIG2, formato, Clippy con `-D warnings` y `git diff --check`. jbig2dec acepta una altura desconocida sin EOS; ese caso se rechaza por el texto explícito de T.88 §7.4.9. | Ninguno. |
| Multipágina: asociación, orden lógico, secuencial/aleatorio y retención; requiere la fila PageInfo y JBG-02 | Cerrado: `two_page_files_match_independent_decoder_in_both_organizations` compara ambos rasters con jbig2dec 0.20 en secuencial/aleatorio y límites exactos de salida, páginas y segmentos. `two_pages_reuse_a_retained_global_pattern_in_both_organizations` verifica referencia global retenida, liberación, tipos prohibidos y límite exacto de referencias. `two_page_output_follows_page_associations_in_both_organizations` intercambia asociaciones y exige páginas devueltas en orden numérico con cada raster externo unido a su número; `two_page_declared_count_matches_both_file_organizations` acepta recuento conocido 2/desconocido y rechaza 0/1/3/`u32::MAX`. `embedded_physical_orders_preserve_independent_two_page_sample_pixels` prueba órdenes físicos y referencias por número lógico. Pasan 177 contratos públicos JBIG2, Clippy `-D warnings`, formato y diff. | Ninguno. |
| Stripes y EOS: crecimiento, tamaño máximo, altura final y límites; requiere PageInfo | Cerrado: `striped_page_without_stripe_markers_allows_zero_maximum_stripe_size` cubre página de altura conocida sin EOS y altura desconocida con máximo cero, que T.88 permite si la primera fila final es cero. `striped_page_maximum_and_end_row_boundaries_follow_t88` prueba una y dos stripes, tamaño máximo exacto/uno menos, EOS repetido/decreciente, fuera de altura y overflow. `generic_refinement_two_stripes_match_poppler_pixels` compara los 48 bytes de ambas plantillas con Poppler; `striped_refinement_rejects_region_crossing_or_revisiting_closed_stripes` rechaza cierre antes del borde inferior y modificación de stripe cerrada; `end_of_stripe_body_and_final_region_order_are_enforced` exige cuerpo EOS de 4 bytes y que ninguna región siga al EOS final. `striped_unknown_height_charges_exact_public_resource_limits` prueba exacto/uno menos de input/output/segments/pages/allocation/work. Pasan 181 contratos públicos, Clippy `-D warnings`, formato y diff. jbig2dec 0.20 produce 8×2 para dos EOS con filas finales 0 y 2, mientras T.88 §7.4.9 exige 8×3; también rechaza máximo cero por intentar reservar una imagen vacía. Se usa la regla normativa y el oráculo Poppler para los rasters de dos stripes. | Ninguno. |
| Composición de regiones: operadores, prioridad, recorte y restricciones de página; requiere multipágina y stripes | Cerrado: `mixed-composition-page.jb2` combina texto aritmético, halftone Annex H y región genérica MMR con superposición real. `generate_mixed_page_composition.py` reproduce 22 variantes y sus PDF; `pdfimages` de Poppler 24.02.0 y jbig2dec 0.20 aceptan todas. `mixed_text_halftone_generic_operators_order_and_clipping_match_external_pixels` verifica OR/AND/XOR/XNOR/REPLACE, fondo 0/1, prioridad al invertir el orden, recorte derecho y rasters completos de 37×8. `mixed_page_enforces_operator_override_and_colour_composition` prueba permiso de operador y rechazo de operador no REPLACE en página con color, seguido de aceptación con las tres regiones REPLACE. Poppler discrepa del AND normativo en un píxel; ambos oráculos omiten el fondo inicial negro en los casos con valor 1. Esos tres rasters se fijan por la tabla de verdad T.88 y por el contrato previo de fondo. Pasan 183 contratos públicos, formato, Clippy `-D warnings`, diff y equivalencia exacta del fixture regenerado. | Ninguno. |
| EOP/EOF y ausencia de salida parcial; requiere las cuatro filas anteriores | Cerrado: `two_page_files_and_embedded_page_reject_every_truncated_prefix` rechaza todos los prefijos incompletos de los archivos secuencial/aleatorio de dos páginas y del flujo embebido mixto, incluso cuando una página anterior ya terminó. `end_markers_close_pages_once_before_standalone_eof` rechaza EOF antes de EOP y EOP duplicado en archivo y flujo embebido; las pruebas previas cubren asociaciones, cuerpos no vacíos, datos posteriores y extensiones tras EOP. `pdf_stream_without_eop_requires_complete_final_region` verifica el cierre implícito exigido por PDF, la polaridad del filtro y el rechazo de cada truncamiento dentro de la última región. Se corrigió `Jbig2Decoder::decode`: la API pública admite ahora flujo PDF sin EOP, tal como documenta, conservando el rechazo de los prefijos truncados. Pasan 186 contratos públicos, 145 pruebas internas JBIG2, formato, Clippy `-D warnings` y diff. | Ninguno. |
| Regresión y evidencia integrada del criterio; requiere las cinco filas anteriores | Cerrado: sobre el código final de JBG-11 pasan 186 contratos públicos y 145 pruebas internas JBIG2. `cargo fmt --all -- --check`, Clippy con `-D warnings` y `git diff --check` pasan. Los rasters de composición de 37×8 se compararon con Poppler y jbig2dec; las discrepancias precisas se registran en la fila de composición y las de stripes en su fila. Los prefijos completos/incompletos se verificaron en ambas organizaciones y en el filtro PDF. Estado limpio tras `e626bb7c` y `b5e570b6`; todas las cinco filas anteriores están cerradas. | Ninguno. |

### JBG-13: verificaciones necesarias para cerrar el criterio activo

Cerrar cada fila antes de empezar la siguiente. Los casos de integración PDF que
también pertenezcan a API-05/06 sirven de evidencia, pero su cierre integral se
hará en el orden de esos criterios.

| Caso y dependencia | Estado y evidencia actual | Pendiente para el cierre |
| --- | --- | --- |
| Orden y referencias entre stream de página y JBIG2Globals; requiere JBG-01/02/11 | Cerrado: `pdf_globals_cross_stream_order_retention_and_associations_are_checked` usa el patrón global 0 y la región de página que lo refiere; confirma byte nativo `40` (inverso del `bf` de Poppler), mismo raster con orden físico invertido, error específico para global liberado, número duplicado, global con asociación de página, región asociada a página sin PageInfo y segmento global dentro del stream de página. `embedded_physical_orders_preserve_independent_two_page_sample_pixels` cubre seis órdenes físicos y referencias numéricas ilegales. Prueba focal, formato y Clippy `-D warnings` verdes. | Ninguno. |
| Dos o más imágenes PDF con globals compartidos y parámetros de filtro; requiere la fila anterior | Cerrado: los tres contratos anteriores prueban dos XObjects con el mismo global 9, globals directos, globals filtrados con predictor y `/Filter` indirecto. `two-page-shared-pdf-mixed-filters.pdf` añade cadenas `ASCIIHexDecode → JBIG2Decode` y `FlateDecode → JBIG2Decode` con `DecodeParms` indexados; el global compartido combina Flate, predictor PNG, nombre de filtro y parámetros indirectos. `shared_globals_decode_two_distinct_image_filter_chains` exige las dos salidas PDF exactas `bf` y `5fbf` y comprueba referencia 9 en el índice 1 de ambos XObjects. `qpdf --check`, `pdfimages` de Poppler 24.02.0, 6 pruebas públicas focales de globals, formato, Clippy `-D warnings`, JSON de procedencia y diff pasan. | Ninguno. |
| Ausencia, corrupción, ciclos y límites de globals sin salida parcial; requiere las dos filas anteriores | Cerrado: `pdf_globals_failures_are_typed_and_do_not_poison_later_images` prueba global omitido, objeto de tipo entero, stream truncado y ciclo indirecto 9↔10; exige error concreto y, tras cada fallo en el mismo documento, la imagen válida vuelve a producir `bf`. `two-page-shared-pdf-cyclic-globals.pdf` es un fixture inválido intencional (qpdf avisa de los dos cuerpos de referencia indirecta) y su procedencia/SHA quedan registrados. `two_pdf_images_reuse_one_jbig2_globals_stream` verifica límites de salida 1/0 y 2/1; `shared_jbig2_globals_resolve_indirect_filter_parameters` verifica límite intermedio del global 23/22. Pasan 7 pruebas focales de globals, formato, Clippy `-D warnings`, JSON de procedencia y diff. | Ninguno. |
| Regresión y evidencia diferencial de JBG-13; requiere las tres filas anteriores | Cerrado: pasan 189 contratos públicos JBIG2 sobre el estado final, Clippy `-D warnings`, formato y diff; las 145 pruebas internas JBIG2 ejecutadas al cerrar JBG-11 siguen aplicando porque desde entonces solo cambiaron pruebas, generadores y documentación. El PDF positivo de dos cadenas supera `qpdf --check` y Poppler 24.02.0 extrae los dos rasters previstos; los SHA-256 de ambos PDF nuevos coinciden con `provenance.json`. Los límites exactos/uno menos y las rutas negativas quedan en las filas anteriores. Árbol limpio tras `c9772eb1`, `73a79060` y `ceca42bf`. | Ninguno. |

### JBG-12: verificaciones de cierre

Las cinco filas se cerraron en el orden de sus dependencias. El oráculo de color
se construyó después de los casos comprobables con norma y fixtures binarios.

| Caso y dependencia | Estado y evidencia actual | Pendiente para el cierre |
| --- | --- | --- |
| Perfiles del anexo F: pertenencia, restricciones de regiones/codificación, stripes y límites; requiere JBG-03/05/07/11 | Cerrado: conciliación F.1–F.8 detallada abajo. El nuevo stream aritmético IAAI=2, plantilla de refinamiento de 10 píxeles, símbolo exportado y texto reproduce bajo perfil 1 los 12 bytes de raster de `jbig2dec` 0.20 sin avisos; perfil 6 falla específicamente por `REFAGGNINST` tanto temprano como tardío. `profile_six_accepts_arithmetic_template_one_text_in_two_stripes` demuestra el control positivo completo. Pasan 192 contratos públicos JBIG2, incluidos 24 focales de perfiles; Clippy estricto, formato y diff verdes. Commit de vector negativo `b6193bb5`; el control positivo se registra con este cierre. | Ninguno. |
| Extensiones, comentarios y retención diferida; requiere JBG-02/11 | Cerrado contra [T.88 §7.2.3, §7.4.14–15](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items): `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15` prueba bits 29–31, tipos registrados, comentarios Latin-1/UCS-2, error tipado de extensión necesaria desconocida y rechazo del bit reservado ausente. `multi_byte_comment_uses_ucs2_code_units` prueba códigos válidos y sustitutos inválidos. `optional_extension_payload_has_exact_public_work_boundary` prueba cabeceras truncadas, payload opcional de 2 048 bytes, raster intacto y Work exacto/uno menos. `deferred_non_retain_lives_only_through_attached_extensions` prueba cadena adjunta, interrupción y referencia caducada en stream embebido y archivo aleatorio. Pasan 193 contratos públicos, Clippy estricto, formato y diff. | Ninguno. |
| Paletas y secciones T.45: IDs, precisión, referencias y presupuestos; requiere las dos filas anteriores | Cerrado contra [T.88 Amd. 3, §6.4.12/§6.8.4/§7.4.16](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-201105-S%21Amd3%21PDF-E&lang=e&type=items) y [T.45 §2.1.2](https://www.itu.int/rec/T-REC-T.45-200002-I/en): 32 colores predeterminados contrastados con tabla AMD3-3; RGB/sRGB/Adobe RGB, CPNCOMP=3 y CPCOMPLEN=1/2/4, NVALS=0 y payload exacto. RUNLEN=0, 255, 260 y 65535, suma 65536 en dos runs, NVALS enorme rechazado por Work antes de asignar. `t45_text_palette_ids_follow_referred_palette_order_and_boundaries` prueba orden de dos paletas e ID 33/34; `t45_colours_each_annex_h_text_instance_including_refinement` comprueba cuatro instancias. `t45_wide_palette_and_text_section_have_exact_public_resource_limits` verifica raster U32 y límites públicos Input/Allocation/Output/Work exacto/uno menos, además de paleta vacía fuera de rango. Pasan 7 pruebas de paleta, 6 de sección T.45 y 195 contratos públicos JBIG2; Clippy estricto, formato y diff verdes. | Ninguno. |
| Composición de color: texto, regiones binarias, intermedias y recorte; requiere las tres filas anteriores | Cerrado: `t45_colours_each_annex_h_text_instance_including_refinement` contrasta cuatro colores por instancia y cobertura con el raster Annex H verificado por Poppler; `t45_coloured_text_clips_at_page_right_and_bottom` cubre recorte. `colour-composite-page.jb2` contiene seis regiones de texto en 3×2: rojo, azul, verde y amarillo, una región binaria negra, solapamiento de primer plano y un píxel transparente que REPLACE borra. `generate_jbig2_colour_composite_oracle.py` analiza el stream terminado, obtiene seis máscaras con `jbig2dec` 0.20 sin diagnósticos, interpreta separadamente los IDs T.45 conforme a tabla AMD3-3 y compone todo el raster RGBA; el contrato público compara sus 24 bytes exactos. El oráculo es independiente para este stream, no un decodificador T.45 general. `coloured_intermediate_generic_refines_to_black_at_region_position` y `coloured_intermediate_text_feeds_bilevel_refinement` cubren la sustitución binaria del buffer auxiliar según T.88 §6.3/§8.2. El TT8 oficial no se usa como oráculo positivo porque su entropía sigue siendo inválida; el decodificador de muestra es no determinista con T.45 conforme, como se detalla abajo. Pasan 199 contratos públicos JBIG2, formato y Clippy del test. | Ninguno. |
| Regresión y evidencia integrada de JBG-12; requiere las cuatro filas anteriores | Cerrado: 199 contratos públicos JBIG2 y 149 pruebas internas `parser::filter_impls::jbig2::` pasan con `compression`; formato, Clippy `-D warnings` de biblioteca y del test, JSON de procedencia y `git diff --check` verdes. El generador reproduce el stream SHA-256 `4462411fbaeed79f688e4ece39955ca638270ef17115cc71b43df7c0791f46fc` y el raster RGBA SHA-256 `2b5bb8174a96cd18261eebefe2f1b5f1dbe332b7ac627e07210f27c137a8cd07`; `jbig2dec` 0.20 decodifica las seis máscaras sin diagnósticos. Los límites y negativas de perfiles, extensiones y T.45 permanecen en las filas anteriores. | Ninguno. |

Investigación del oráculo cromático (2026-11-30): el stream exploratorio
`/tmp/issue882-itu-color-default-conform.jb2` (SHA-256
`8a3d5c3d2bb8ba5eb39a5a9e392d04a3381a9f7653ca4bb6e2cc33e3a7a38aef`)
declara cinco IDs T.45 con `NCOMP=1` y `COMPLEN=1`. El decodificador de muestra
ITU termina sin error, pero dos ejecuciones con la misma entrada producen BMP
distintos (SHA-256 `696a88f75a3f65dd696cdb55f394c815716e142219c294b530d89347b07c668b`
y `876e32adbeb5994585d90481c41953f27ec420140b3a806262d64199d5b2499d`).
La causa visible en `T45_codec.cpp::T45_Dec` y
`Jbig2DEC.cpp::SymbolAggregate_MQDec/Jbig2_ImageMarg` es que el primero reserva
cinco escalares y los segundos indexan `Col[textCount*3]` y leen tres componentes
por instancia: el último acceso desborda el arreglo. Ese BMP no es un oráculo
reproducible ni valida los IDs de paleta. El stream TT8 conserva además la
discrepancia de entropía documentada arriba; reparar solo el acceso fuera de
límite no bastaría para declararlo conforme. La primera vía se completó para
un stream nuevo y conforme con `generate_jbig2_colour_composite_oracle.py`,
como consta en la fila de composición.

Conciliación de perfiles contra [T.88 Anexo F](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) y [Enmienda 2, tabla F.8](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200306-S%21Amd2%21PDF-E&lang=e&type=items):

| Perfil | Reglas comprobadas en la API pública | Contratos discriminantes |
| --- | --- | --- |
| F.1 | Sin restricciones de codificación; lista global, pertenencia de página y presupuesto de validación. | `profiles_are_parsed_in_logical_order_and_page_profiles_are_more_restrictive`, `profile_membership_validation_charges_sorting_work_before_comparison`, base del oráculo de agregación aritmética. |
| F.2 | Codificación genérica y datos numéricos aritméticos; refinamiento y halftone permitidos. | `profiles_enforce_generic_coding_even_when_page_profile_is_late`, `profiles_enforce_symbol_and_text_numerical_coding`, `refinement_template_zero_uses_two_adaptive_pixels_and_respects_profiles`. |
| F.3 | Genérica aritmética de 10/13 píxeles, refinamiento de 10, sin skip, datos aritméticos. | `profiles_apply_generic_template_limits_to_direct_symbol_bitmaps`, `profile_three_rejects_thirteen_pixel_text_refinement_before_numerical_coding`, `profile_three_decodes_arithmetic_template_one_refined_text`, `profile_three_rejects_skip_with_compatible_arithmetic_patterns_and_planes`. |
| F.4 | Genérica MMR, refinamiento de 10 píxeles, sin skip, datos Huffman. | `profiles_enforce_generic_coding_even_when_page_profile_is_late`, `refinement_template_zero_uses_two_adaptive_pixels_and_respects_profiles`, `profiles_enforce_symbol_and_text_numerical_coding`, `profiles_reject_incompatible_halftone_and_pattern_coding_even_when_late`. |
| F.5 | Genérica MMR, sin refinamiento ni skip, datos Huffman. | `restrictive_profiles_reject_refinement_regions_even_when_declared_late`, `profiles_enforce_symbol_and_text_numerical_coding`, `profiles_reject_incompatible_halftone_and_pattern_coding_even_when_late`. |
| F.6 | Reglas de F.3 más dos stripes, regiones inmediatas, separación de texto y REFAGGNINST=1. | `profile_six_accepts_arithmetic_template_one_text_in_two_stripes`, `low_memory_profiles_require_two_actual_stripes`, `low_memory_profiles_reject_intermediate_regions_before_and_after_declaration`, `low_memory_profile_separates_text_from_generic_regions_by_stripe`, `low_memory_profile_separates_text_from_halftone_regions_by_stripe`, `arithmetic_multiple_aggregation_with_ten_pixel_template_reaches_profile_six_instance_rule`. |
| F.7 | Reglas de F.5 más dos stripes, regiones inmediatas, separación de texto y REFAGGNINST=1. | Mismos contratos de stripes/regiones y `low_memory_profiles_require_one_instance_per_refined_symbol` con codificación Huffman. |
| F.8 | Genérica aritmética extendida de 16 píxeles, AT vertical 0…−31, sin refinamiento ni otros tipos de región, dos stripes. | `profile_eight_restricts_extended_generic_at_to_preceding_32_lines`, `profile_eight_rejects_nongeneric_segments_without_halftone_skip`, `low_memory_profiles_require_two_actual_stripes`, `restrictive_profiles_reject_refinement_regions_even_when_declared_late`. |

### JBG-14: límites exactos en todas las rutas (cerrado)

Cerrar una fila antes de iniciar la siguiente. Cada frontera debe probar el
valor exacto que permite terminar y el valor inmediatamente inferior que falla
con `ResourceLimit` del recurso correcto, sin salida parcial. Las pruebas
existentes pueden acreditar una ruta si siguen cubriendo el estado actual;
registrar los huecos concretos antes de añadir casos.

| Caso y dependencia | Estado y evidencia actual | Pendiente para el cierre |
| --- | --- | --- |
| Inventario de rutas y cargos; requiere JBG-03–13 | Cerrado: la matriz inferior enumera todas las familias despachadas por `BoundedDecoder`, las siete clases de recurso, la evidencia exacta existente y un fixture o contrato concreto para cada hueco. Los casos se ejecutarán por las cinco filas siguientes, sin cambiar de criterio. | Ninguno. |
| Fronteras de entrada y segmentos; requiere inventario | Cerrado: `long_form_seven_references_matches_jbig2dec_page` exige S=11/R=7 y errores tipados S=10/R=6; `two_page_files_match_independent_decoder_in_both_organizations` exige I exacta/uno menos en ambos órdenes; `embedded_globals_have_exact_combined_input_boundary` exige I igual a página cerrada + globals para ambas imágenes compartidas; `embedded_segment_families_enforce_resource_and_error_contracts` exige I exacta/uno menos en once rutas de entropía, segmentos y metadatos; `encoded_globals_count_toward_combined_input_budget` exige I exacta/uno menos en globals crudos y ASCIIHex. Los contratos previos de truncamiento cubren prefijos de cabecera/carga, longitud conocida e indeterminada, terminadores y entropía. El fixture PDF carece de End of Page; se añadió ese segmento solo al caso de API nativa. | Ninguno. |
| Fronteras de salida y páginas; requiere entrada | Cerrado: `embedded_segment_families_enforce_resource_and_error_contracts` prueba O igual a bytes públicos de raster/índices/cobertura y uno menos en once rutas; `two_page_files_match_independent_decoder_in_both_organizations` prueba O=3/2 y P=2/1 en ambos órdenes; `striped_unknown_height_charges_exact_public_resource_limits` y `generic_refinement_two_stripes_match_poppler_pixels` prueban O=48/47 para dos stripes con altura desconocida y conocida; `colour_page_output_limit_covers_indices_and_coverage`, `t45_wide_palette_and_text_section_have_exact_public_resource_limits` y `page_output_budget_counts_row_padding_and_checked_colour_dimensions` prueban color, precisión de paleta, relleno de fila, producto exacto/uno menos y rechazo de dimensiones extremas antes de asignar. | Ninguno. |
| Fronteras de asignación y scratch; requiere salida | Cerrado: `embedded_segment_families_enforce_resource_and_error_contracts` prueba A mínima/uno menos en once rutas, incluidos diccionarios, texto, contextos MQ retenidos, tabla Huffman personalizada, patrones, planos MMR/MQ, máscara de skip, refinamiento, color, perfiles y buffer auxiliar; `t45_wide_palette_and_text_section_have_exact_public_resource_limits` prueba paleta de precisión alta; `globals_filter_name_storage_and_stage_dispatch_are_budgeted`, `hex_filter_chain_charges_intermediate_storage_and_work` y `lzw_globals_use_shared_work_and_storage_limits` prueban almacenamiento y scratch de globals filtrados con A exacta/uno menos. `globals_hex_storage_is_reserved_before_decoding` prueba reserva anterior a la interpretación del contenido. | Ninguno. |
| Fronteras de trabajo; requiere asignación | Cerrado: `embedded_segment_families_enforce_resource_and_error_contracts` prueba W mínimo/uno menos en once rutas de decodificación y composición; `segment_reference_validation_charges_each_scan` y `retention_application_charges_reference_and_self_flag_work` prueban los escaneos de referencias con W exacto/uno menos; `profile_membership_validation_charges_sorting_work_before_comparison` prueba W exacto/uno menos en 2.048 perfiles; `direct_region_composition_charges_clipped_work_before_drawing` prueba 100/99 y 25/24 sin modificación parcial del bitmap; `arithmetic_text_types_reject_instance_mismatch_and_truncation_without_partial_page` y `optional_extension_payload_has_exact_public_work_boundary` prueban errores sin página parcial y payload de extensión W exacto/uno menos. | Ninguno. |
| Regresión y evidencia integrada de JBG-14; requiere las cinco filas anteriores | Cerrado: sobre el estado final pasan 202/202 contratos públicos de `issue_882_jbig2_contracts` y 149/149 pruebas internas `parser::filter_impls::jbig2`; `cargo fmt --all --check`, Clippy de biblioteca y contratos con `-D warnings`, y `git diff --check` pasan. No se añadieron fixtures: los casos nuevos reutilizan streams y oráculos ya versionados; los dos streams PDF sin End of Page se completan únicamente dentro de las pruebas de API nativa. | Ninguno. |

Inventario cerrado sobre el estado `7140355b` para la primera fila. `I/O/A/W`
significan `Input`/`Output`/`Allocation`/`Work`; `S/R/P` significan
`Segments`/`References`/`Pages`. Una celda sin prueba exacta permanece
pendiente aunque haya un rechazo con límite arbitrario o una prueba interna
que solo inspeccione el cargo.

| Ruta | Fronteras exactas ya demostradas | Hueco comprobable |
| --- | --- | --- |
| Entrada embebida y standalone, metadatos 48/49/50/51 y S/R/P | `public_decode_applies_each_resource_limit_and_returns_owned_pixels` demuestra I/O para página mínima; `standalone_checks_page_count_reserved_flags_and_explicit_limits` demuestra I/O/S/P para archivo mínimo; `two_page_files_match_independent_decoder_in_both_organizations` demuestra O/S/P exactos en dos páginas secuenciales y de acceso aleatorio; `two_pages_reuse_a_retained_global_pattern_in_both_organizations` demuestra R=2/1 en ambos órdenes. La fila activa de entrada añadió S=11/10 y R=7/6 tipados para `long-header-seven-references.jb2`, e I combinado exacto para `two-page-shared-pdf-globals.jb2` y sus dos páginas. | Archivo aleatorio y globals filtrados: A/W exactos de metadatos y trabajo de referencias, usando `two-page-shared-pattern-random.jb2` y `two-page-shared-pdf-predictor.pdf`. |
| Diccionario de símbolos tipo 0, exportación, agregación y contextos | JBG-06 demuestra raster/errores; `profiles_apply_generic_template_limits_to_direct_symbol_bitmaps` acota W en una ruta. | I/O/A/W exacto/uno menos usando `annex-h-refinement-globals.jb2` (MQ), `huffman-export-first-globals.jb2` (Huffman), `arithmetic-profile6-multiple-aggregation-page.jb2` (agregación) y `context-reuse-globals.jb2` (contextos), con sus páginas respectivas. |
| Texto tipos 4/6/7 | `arithmetic_text_types_have_exact_public_resource_boundaries` demuestra I/O/A/W exacto/uno menos para las tres rutas aritméticas; `t45_wide_palette_and_text_section_have_exact_public_resource_limits` demuestra I/O/A/W en texto T.45 de precisión alta. | I/O/A/W de Huffman con `custom-text-page.jb2` y `huffman-export-first-page.jb2`; refinamiento por instancia y múltiples símbolos con `annex-h-refinement-page.jb2`; IDs T.45 con `colour-composite-page.jb2`. |
| Patrones y halftone tipos 16/20/22/23 | `annex_h_halftone_region_matches_poppler_pixels_and_output_limit` demuestra O; JBG-07/08 demuestran raster MQ/MMR, planos y skip. | I/A/W de `annex-h-halftone-page.jb2` (MQ), `mmr-halftone-two-planes-page.jb2` (MMR) y `arithmetic-halftone-skip-mixed-page.jb2` (skip); O para intermedios con el fixture de JBG-07. |
| Genérica tipos 36/38/39 y refinamiento 40/42/43 | `generic_refinement_public_budget_boundaries_are_enforced` demuestra O/W en plantillas 0 y 1; JBG-03/04 demuestran raster externo y truncamientos. | I/A de `generic-refinement-page-template-0-page.jb2` y plantilla 1; I/O/A/W de genérica MQ en `arithmetic-tpgd-jbig2enc.jb2` y MMR en `jbig2-auxiliary-generic-page.jb2`; copia/recorte con `generic-refinement-interior-template-1-page.jb2`. |
| Página, stripes y color 48/50/54 | `striped_unknown_height_charges_exact_public_resource_limits` demuestra I/O/A/W en altura desconocida; `colour_page_output_limit_covers_indices_and_coverage` demuestra O y `t45_wide_palette_and_text_section_have_exact_public_resource_limits` demuestra I/O/A/W en una ruta cromática. | Páginas múltiples con `two-page-random.jb2`, stripes conocidas con `generic-refinement-stripes-template-1-page.jb2`, capas RGB/recorte con `colour-composite-page.jb2`, y buffers auxiliares con `jbig2-auxiliary-generic-page.jb2`: A/W exactos y dimensiones extremas antes de asignar. |
| Tablas 53, perfiles 52, extensiones 62 y paletas 54 | `optional_extension_payload_has_exact_public_work_boundary` demuestra W; `t45_wide_palette_and_text_section_have_exact_public_resource_limits` demuestra I/O/A/W de una paleta; hay cargo W en perfiles y retención diferida. | Tablas Huffman de `custom-text-globals.jb2`, perfil tardío de `profiles_enforce_generic_coding_even_when_page_profile_is_late`, comentario de `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15`, paletas múltiples de `t45_text_palette_ids_follow_referred_palette_order_and_boundaries`: A/W/S/R exactos. |
| Globals filtrados y cadenas PDF | Los tests internos `globals_filter_name_storage_and_stage_dispatch_are_budgeted`, `hex_filter_chain_charges_intermediate_storage_and_work` y `lzw_globals_use_shared_work_and_storage_limits` prueban fronteras A/W concretas. | I/O/A/W de globals directos/indirectos en `two-page-shared-pdf-mixed-filters.pdf` y `two-page-shared-pdf-predictor.pdf`, por API pública y con un único presupuesto; sin doble cargo ni bypass. |

### JBG-15: errores, tolerancias y ausencia de éxito parcial (cerrado)

Cerrar cada fila en orden. Un rechazo debe comprobar la variante tipada de
`DecodeError`, no solo `is_err()` o el texto del mensaje. Las excepciones de
formato admitidas se prueban con un stream positivo y el límite preciso de lo
admitido; un prefijo truncado no debe convertirse en una página válida.

| Caso y dependencia | Estado y evidencia actual | Pendiente para el cierre |
| --- | --- | --- |
| Inventario de rutas de error y excepciones; requiere JBG-14 | Cerrado: la matriz inferior identifica para cada familia un fixture positivo, rechazo actual y hueco tipado. `DecodeError` separa `InvalidData`, `ResourceLimit`, `AllocationFailed` y `UnknownNecessaryExtension`. El cierre PDF implícito, el EOFB MMR opcional con longitud conocida y extensiones no necesarias son las excepciones ya cubiertas por tests positivos y negativos; las demás mutaciones se tratan como errores. | Ninguno. |
| Prefijos y cabeceras de todas las familias; requiere inventario | Cerrado: `embedded_segment_families_enforce_resource_and_error_contracts` prueba cada prefijo de once páginas de símbolo/texto/patrón/halftone/genérica/refinamiento/color/perfiles/auxiliares y los globals obligatorios de Huffman y contextos MQ, todos con `InvalidData`. `two_page_files_and_embedded_page_reject_every_truncated_prefix` comprueba cada corte de dos archivos standalone y un stream embebido con error tipado, incluso si la primera página ya terminó. El barrido detectó que un fixture aritmético puede decodificarse sin sus globals adjuntos; por eso el requisito de globals se limita a referencias efectivamente necesarias. | Ninguno. |
| Datos malformados por familia; requiere prefijos | Cerrado: `embedded_segment_families_enforce_resource_and_error_contracts` rechaza el tipo reservado 55 en once familias con `InvalidData`; `standalone_checks_page_count_reserved_flags_and_explicit_limits` tipa flags y conteos de archivo; `halftone_region_rejects_non_pattern_and_missing_references`, `generic_refinement_public_decoder_rejects_invalid_flags_geometry_and_entropy`, `arithmetic_text_types_reject_instance_mismatch_and_truncation_without_partial_page`, `huffman_symbol_dictionary_rejects_trailing_segment_bytes` y `huffman_text_region_rejects_trailing_segment_bytes` prueban referencias, geometría, entropía y trailers por ruta; `known_length_generic_mmr_rejects_trailing_non_eofb_data` ahora exige `InvalidData` para el trailer ajeno; `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15` distingue `UnknownNecessaryExtension` de datos inválidos. | Ninguno. |
| Tolerancias expresamente permitidas; requiere datos malformados | Cerrado: `known_length_generic_mmr_accepts_optional_eofb` acepta el mismo raster con y sin EOFB, mientras `known_length_generic_mmr_rejects_trailing_non_eofb_data` exige `InvalidData` para trailer arbitrario; `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15` acepta extensión desconocida no necesaria, rechaza comentario malformado con `InvalidData` y extensión necesaria desconocida con `UnknownNecessaryExtension`; `pdf_stream_without_eop_requires_complete_final_region` acepta el stream PDF completo sin EOP y ahora exige `ParseError::StreamDecodeError` para cada corte del cuerpo final. | Ninguno. |
| No hay éxito parcial en API y PDF; requiere tolerancias | Cerrado: `two_page_files_and_embedded_page_reject_every_truncated_prefix` exige `InvalidData` en todos los cortes de dos archivos con dos páginas, incluso después de finalizar la primera; `pdf_globals_failures_are_typed_and_do_not_poison_later_images` distingue `StreamDecodeError` por globals ausentes/corruptos, `SyntaxError` por tipo incorrecto y `CircularReference` por ciclo, y decodifica de nuevo la imagen original tras cada fallo; `reused_decoder_does_not_return_old_pixels_for_a_truncated_stream` exige error al reutilizar decoder y `empty_jbig2_stream_does_not_synthesize_a_page` exige error para entrada vacía en API nativa y adaptador. | Ninguno. |
| Regresión y evidencia integrada de JBG-15; requiere las cinco filas anteriores | Cerrado: sobre el estado final pasan 203/203 contratos públicos `issue_882_jbig2_contracts` y 149/149 pruebas internas `parser::filter_impls::jbig2`; `cargo fmt --all --check`, Clippy de biblioteca y contratos con `-D warnings`, y `git diff --check` pasan. No se añadieron fixtures: los casos nuevos reutilizan streams y oráculos ya versionados. | Ninguno. |

Inventario de JBG-15 sobre el estado `4d3c6a88`. Los fixtures positivos
indicados ya tienen raster u otro oráculo en los contratos públicos; un test
que solo llama `is_err()` aún no demuestra la variante de error.

| Familia | Fixture positivo y rechazo existente | Hueco concreto |
| --- | --- | --- |
| Cabeceras, orden y cierres standalone/embebido | `two-page-sequential.jb2`, `two-page-random.jb2`; `two_page_files_and_embedded_page_reject_every_truncated_prefix`, `random_access_payload_boundaries_and_all_prefixes_are_exact`, `end_markers_close_pages_once_before_standalone_eof`. | Tipar todos los prefijos y verificar que la primera página no se devuelve si falla la segunda. |
| Símbolos y texto MQ/Huffman, contextos y tablas | `huffman-export-first-page.jb2`, `arithmetic-template1-refined-text-page.jb2`, `context-reuse-page.jb2`; `arithmetic_text_types_reject_instance_mismatch_and_truncation_without_partial_page`, `huffman_symbol_dictionary_rejects_trailing_segment_bytes`, `huffman_text_region_rejects_trailing_segment_bytes`. | Prefijos completos de página/globals con `InvalidData`; malformaciones de tablas y contextos con variante tipada. |
| Patrones, halftone y skip MQ/MMR | `annex-h-halftone-page.jb2`, `mmr-halftone-two-planes-page.jb2`, `arithmetic-halftone-skip-mixed-page.jb2`; `halftone_region_rejects_non_pattern_and_missing_references`, `annex_h_halftone_template0_skip_reuse_rejects_trailing_entropy`. | Prefijos completos y terminadores MMR/MQ tipados. |
| Genérica MQ/MMR, refinamiento y auxiliares | `jbig2-auxiliary-generic-page.jb2`, `generic-refinement-page-template-1-page.jb2`, `jbig2-auxiliary-refinement-page.jb2`; `known_length_generic_mmr_rejects_trailing_non_eofb_data`, `generic_refinement_public_decoder_rejects_invalid_flags_geometry_and_entropy`. | Prefijos completos y cierre de buffer auxiliar; distinguir EOFB opcional de trailer inválido. |
| Página, stripes, perfiles, color y extensiones | `arithmetic-profile6-multiple-aggregation-page.jb2`, `colour-composite-page.jb2`; `striped_refinement_rejects_region_crossing_or_revisiting_closed_stripes`, `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15`, `t45_text_palette_ids_follow_referred_palette_order_and_boundaries`. | Prefijos tipados de metadata/paleta/capas; preservar `UnknownNecessaryExtension` frente a comentario o extensión opcional. |
| Globals y filtro PDF | `two-page-shared-pdf-globals.jb2`, `two-page-shared-pdf-predictor.pdf`; `pdf_globals_failures_are_typed_and_do_not_poison_later_images`, `pdf_stream_without_eop_requires_complete_final_region`. | Cortes en globals crudos/filtrados y no éxito parcial por imagen; verificar que la excepción de EOP no acepta cuerpo truncado. |

### API-03: CCITT público, límite, stride y polaridad (cerrado)

| Caso y dependencia | Estado y evidencia | Pendiente |
| --- | --- | --- |
| Group 3/4 y raster independiente; requiere CCF-01–06 | Cerrado: `bounded_ccitt_group4_normative_modes_match_independent_fax_vectors` usa once vectores `fax`, los modos Pass/H/V, ambas polaridades y límites exacto/uno menos; `group3_and_group4_match_libtiff_across_widths_and_row_patterns` añade strips libtiff de Group 3 y Group 4; `bounded_ccitt_public_filter_recovers_damaged_row_with_exact_limit` prueba recuperación Group 3 acotada con raster externo. | Ninguno. |
| Stride no alineado, polaridad y límite público exacto; requiere el caso anterior | Cerrado: `bounded_ccitt_filter_chain_preserves_non_aligned_pixels_and_polarity` usa cinco píxeles independientes codificados por `fax`, espera exactamente `a8`/`50` en `BlackIs1=true/false`, y ahora comprueba el filtro CCITT aislado con límite 1 que pasa y 0 que devuelve `StreamDecodeError`; la cadena ASCIIHex→CCITT conserva ambos resultados. | Ninguno. |
| Regresión integrada; requiere los dos casos anteriores | Cerrado: pasan 120/120 pruebas de biblioteca filtradas por `ccitt`, `cargo fmt --all --check`, Clippy de biblioteca con `-D warnings` y `git diff --check`. No se añadieron fixtures; el vector de cinco píxeles reutiliza el encoder independiente ya empleado por la prueba. | Ninguno. |

### API-01: página JBIG2 completa y raster público (cerrado)

`pdf_bounded_jbig2_decodes_annex_h_without_page_end_marker` llama a
`decode_stream_with_limit` con un flujo PDF completo de Annex H y globals,
fija el límite en 448 bytes y compara byte por byte con
`annex-h-samples.bin`. El fixture y el raster de 64×56 tienen hashes SHA-256
registrados en la sección de procedencia anterior; `jbig2dec` 0.20 produjo
el mismo PBM. El test focal pasó sobre `5ac719b0`. El stream PDF termina tras
la región final, sin EOP explícito, según el contrato ya cerrado en JBG-13.

### API-02: límite uno menos sobre el mismo stream (cerrado)

El mismo contrato `pdf_bounded_jbig2_decodes_annex_h_without_page_end_marker`
comprueba que el límite 447 devuelve `ParseError::StreamDecodeError` con
`Output limit exceeded (447)`. `decode_stream_with_limit` configura
`DecodeBudget.max_output_bytes=447` antes de llamar al codec, y Page Information
reserva Output antes de asignar el bitmap. Sobre el estado final pasan 203/203
contratos públicos JBIG2, formato, Clippy con `-D warnings` y diff.

### API-04: orden PDF y presupuesto único de cadena (cerrado)

`shared_globals_decode_two_distinct_image_filter_chains` abre un PDF real con
dos imágenes que comparten `JBIG2Globals`: ASCIIHex→JBIG2 y Flate→JBIG2. Los
bytes PDF `bf` y `5f bf` coinciden con el raster extraído por Poppler. El límite
mínimo de cada cadena completa es respectivamente 84 y 86 bytes; 83 y 85
devuelven error de límite en la etapa que lo excede. El global Flate/predictor
compartido tiene frontera 23/22 en
`shared_jbig2_globals_resolve_indirect_filter_parameters`.
`decode_stream_with_limit` crea un solo `DecodeBudget` y lo pasa por cada
etapa; la copia usada por JBIG2 comparte el contador mediante `Rc<RefCell<_>>`.
Los contratos de cadena CCITT/ASCIIHex en CCF-06 cubren el otro codec.
Regresión sobre el estado final: 203/203 contratos JBIG2, 120/120 pruebas
CCITT, formato, Clippy `-D warnings` y diff.

### API-05: Filter y DecodeParms directos e indirectos (cerrado)

`two_pdf_images_reuse_one_jbig2_globals_stream` demuestra Filter como nombre
y DecodeParms como diccionario; `shared_globals_decode_two_distinct_image_filter_chains`
demuestra Filter y DecodeParms como arrays con parámetros en el índice JBIG2.
`shared_jbig2_globals_resolve_indirect_filter_parameters` y
`shared_jbig2_globals_resolve_indirect_filter_name` ejercitan referencias
indirectas reales del PDF. `pdf_filter_and_decode_parms_shapes_have_typed_errors`
rechaza Filter no nominal, DecodeParms de tipo erróneo, diccionario usado con
dos filtros, array de longitud incorrecta, elemento inválido y ciclo indirecto
con `SyntaxError` o `CircularReference` según corresponda. Se reutilizaron PDFs
ya versionados; no se añadieron fixtures. Regresión final: 204/204 contratos
públicos JBIG2, 149/149 pruebas internas, formato, Clippy `-D warnings` y diff.

### API-06: globals indirectos compartidos y presupuesto único (cerrado)

`two_pdf_images_reuse_one_jbig2_globals_stream` y los contratos
`shared_jbig2_globals_resolve_indirect_filter_parameters` y
`shared_jbig2_globals_resolve_indirect_filter_name` decodifican dos imágenes
que comparten el mismo objeto global, incluso con Filter y DecodeParms
indirectos en ese stream. `shared_jbig2_globals_input_is_charged_once_per_pdf_image`
añade una cadena ASCIIHex sobre los globals y prueba, para cada una de las
dos páginas, que Input exacto es página codificada + global codificado;
uno menos devuelve `ResourceLimit::Input`. La prueba reutiliza fixtures
versionados y llama al codec con el mismo `DecodeBudget`, de modo que detecta
un doble cargo al pasar los globals ya decodificados. Regresión final:
204/204 contratos públicos JBIG2, prueba interna focal, formato, Clippy
`-D warnings` y diff.

### API-07: errores de globals sin salida parcial (cerrado)

`pdf_globals_failures_are_typed_and_do_not_poison_later_images` prueba
ausencia y stream corrupto con `StreamDecodeError`, tipo incorrecto con
`SyntaxError`, y ciclo de referencias con `CircularReference`; tras cada
fallo, la imagen original vuelve a producir `bf`. En
`shared_jbig2_globals_resolve_indirect_filter_parameters`, el global
Flate/predictor falla con `StreamDecodeError` por límite 22 y la misma imagen
produce los bytes esperados con 23, en ambas páginas. Ningún fallo devuelve
un `Vec` de salida. Pasan 204/204 contratos públicos JBIG2 y 149/149 pruebas
internas JBIG2; formato, Clippy `-D warnings` y diff están limpios.

### API-08: exceso de recursos antes de reservar memoria (cerrado)

`maximum_dimensions_reject_before_geometric_allocation` usa
`Columns=Rows=u32::MAX` en CCITT y comprueba `Allocation limit` antes del
bitmap. `budgeted_group4_allows_wide_row_when_caller_limits_permit` prueba
una fila de 500 000 píxeles: A/W/O exactos pasan y uno menos devuelve el error
tipado correspondiente, incluido el límite de salida del adaptador. En JBIG2,
`page_output_budget_counts_row_padding_and_checked_colour_dimensions` rechaza
el producto de dimensiones extremo; `long_form_seven_references_matches_jbig2dec_page`
prueba S=11/10 y R=7/6; `embedded_segment_families_enforce_resource_and_error_contracts`
prueba A/W exacto y uno menos en once rutas. Page Information reserva Output
antes de construir el bitmap; `DecodeBudget` reserva asignaciones antes de
`try_reserve`. Sobre el estado final pasan 120/120 pruebas CCITT y 204/204
contratos JBIG2; formato, Clippy `-D warnings` y diff.

### API-09: entrada inválida y recuperación delimitada (cerrado)

`two_page_files_and_embedded_page_reject_every_truncated_prefix` comprueba
todos los prefijos incompletos de streams secuenciales, aleatorios y PDF, con
error tipado incluso después de una primera página completa.
`standalone_checks_page_count_reserved_flags_and_explicit_limits` rechaza
flags reservados y recuentos de páginas incoherentes.
`embedded_segment_families_enforce_resource_and_error_contracts` rechaza
segmentos reservados y los prefijos incompletos de once familias.
`extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15`
rechaza extensiones necesarias desconocidas y admite las opcionales;
`pdf_stream_without_eop_requires_complete_final_region` delimita la única
omisión de EOP admitida por la ruta PDF. En CCITT,
`bounded_ccitt_public_filter_recovers_damaged_row_with_exact_limit` compara
el raster recuperado con el oráculo, exige `DamagedRowsBeforeError=1` y
comprueba el límite exacto de tres bytes; cero filas permitidas o dos bytes
de límite devuelven `StreamDecodeError`.
`bounded_ccitt_rejects_unaligned_codes_after_explicit_eol` comprueba el error
tipado para códigos mal alineados. Sobre el estado final pasan 120/120 pruebas
CCITT y 204/204 contratos JBIG2; formato, Clippy `-D warnings` y diff.

### API-10: ausencia de página completa (cerrado)

`empty_jbig2_stream_does_not_synthesize_a_page` comprueba el rechazo tipado
de stream vacío en el codec y el filtro público con límite; también rechaza un
prefijo de cabecera, un End of Page sin Page Information y una cabecera de
archivo autónomo que declara una página pero no contiene segmentos. Ninguno
devuelve el antiguo byte sintético `[0]`. `reused_decoder_does_not_return_old_pixels_for_a_truncated_stream`
comprueba que un decoder reutilizado falla al recibir un stream truncado tras
una página válida, sin devolver los píxeles anteriores.
`two_page_files_and_embedded_page_reject_every_truncated_prefix` rechaza cada
prefijo incompleto, incluso después de una página completa. Sobre el estado
final pasan 204/204 contratos públicos JBIG2, formato, Clippy `-D warnings`
y diff. Los 31 criterios quedan cerrados; sigue la puerta final de suite
completa y conciliación de evidencia.

### Puerta final: conciliación y validación de #882

La matriz de cierre contiene exactamente 31 filas CCF/JBG/API, todas cerradas
sin una fila pendiente, activa o bloqueada. `cargo test -p oxidize-pdf --quiet`
terminó con código 0 sobre `9a11aa4c`: 7056 tests de biblioteca y todas las
pruebas de integración y documentación del paquete, incluidos los 204
contratos públicos JBIG2. `cargo clippy -p oxidize-pdf --all-targets --
-D warnings`, `cargo fmt --all --check` y `git diff --check` terminaron con
código 0 en el mismo estado.

Como comprobación adicional, `cargo test -p oxidize-pdf --no-default-features
--lib --quiet` reprodujo los ocho fallos ajenos a #882 ya descritos en
«configuración sin `compression`»: 7028 pruebas aprobadas, ocho fallidas y
tres ignoradas. Las ocho pruebas asumen Flate en extracción, lectura o
escritura. En esa misma configuración, `cargo test -p oxidize-pdf
--no-default-features --lib ccitt --quiet` pasó 119/119 y el filtro `jbig2`
pasó 158/158. Por tanto, el cierre de #882 está verificado en la configuración
predeterminada y en los codecs sin features; la suite global sin features
conserva esa deuda de pruebas fuera del alcance de #882.

### Corrección de CI del PR #889

Los 16 generadores C/C++ usados históricamente para crear oráculos se
retiraron del repositorio: la política del proyecto prohíbe esos archivos
incluso dentro de `tests/fixtures`. Los datos binarios, hashes y la
procedencia histórica de los oráculos se conservan. El generador Python de
refinamiento reutiliza ahora el strip MMR ya versionado y verifica que su
bitmap de origen coincide. Esta corrección no cambia los bytes de fixtures.
Los flags internos de color y operador de página se guardan en `PageBuffer`
para mantener la forma pública original de `PageInfo` y superar SemVer.
