# Decisión de arquitectura — JBIG2 y CCITT (#882)

## Decisión

Conservar los decodificadores JBIG2 ya presentes en el proyecto como fuente de
los algoritmos, pero añadir una ruta estricta y acotada con interfaces propias.
La API acotada no debe llamar a `decode_jbig2` ni a `decode_ccitt`, porque ambas
rutas actuales pueden asignar sin compartir el límite que recibe
`decode_stream_with_limit`. No integrar directamente `hayro-jbig2 0.3.0`:
limita cada bitmap por dimensión, pero no acepta un presupuesto acumulado para
las asignaciones internas y su salida es bilevel; el flag de extensión de color
se parsea y descarta. Esto no satisface el contrato de memoria ni la cobertura
T.88 acordada.

La implementación se divide en límites ya testeables por contrato:

1. `DecodeBudget`: único dueño del presupuesto por decodificación, con cargos
   comprobados para input, output, dimensiones/píxeles, memoria temporal, trabajo,
   segmentos y referencias. Toda reserva dinámica de la ruta estricta pasa por
   una reserva fallible antes de inicializar memoria.
2. Parser JBIG2: lectura de cabeceras/cuerpos con longitudes y offsets
   comprobados; sin saltar segmentos reservados, datos truncados o bytes
   sobrantes silenciosamente.
3. Gestor del documento: referencias, orden de segmentos, globals, páginas,
   stripes y retención. Produce segmentos decodificados o un error; nunca
   convierte fallos en una página parcial exitosa.
4. Decodificadores por clase: entropía Huffman, aritmética y MMR; regiones
   genéricas/refinamiento, símbolos/texto y patrones/halftone. Cada decodificador
   recibe el mismo presupuesto y una vista acotada de sus entradas.
5. Compositor: reserva dimensiones y crecimiento antes de combinar regiones;
   representa píxeles bilevel y cualquier extensión de color sin pérdida.
6. Adaptadores PDF: seleccionan parámetros por filtro, resuelven `/JBIG2Globals`
   mediante el documento y aplican la polaridad/salida PDF, sin ampliar el
   presupuesto entre globals, filtros de una cadena y página.
7. CCITT estricto: lector de bits, modos T.4/T.6, referencia de fila y escritor
   empaquetado como componentes separados; evita el fallback 2D→1D y limita
   output y filas de trabajo antes de reservar.

## Aplicación de SOLID

- **SRP:** framing, semántica de segmentos, codec, composición e integración PDF
  tienen responsabilidades separadas y contratos de error independientes.
- **OCP:** nuevos tipos/modos se añaden al despacho explícito y a la matriz de
  pruebas; los desconocidos/reservados fallan en vez de descartarse.
- **LSP:** decodificadores Huffman/arimético/MMR y de regiones comparten
  precondiciones explícitas (entrada acotada, presupuesto y error tipado), sin
  fallback que cambie el modo pedido.
- **ISP:** los codecs reciben solo las operaciones de lectura, reserva y
  referencias necesarias; no acceden al `PdfDocument` ni a todos los segmentos.
- **DIP:** el adaptador PDF depende de la interfaz interna de decodificación y
  presupuesto, no de asignaciones o parsers concretos; los oráculos quedan solo
  en pruebas.

## Orden de implementación

1. Corregir errores estructurales y establecer el presupuesto compartido.
2. Implementar adaptadores acotados de primitivas ya verificadas y mantener
   pruebas RED por cada hueco normativo.
3. Completar JBIG2 incluyendo todas las filas JBG-01..15; los tipos 52/54/62,
   color, tablas Huffman, refinamiento y perfil no pueden quedar ignorados.
4. Completar CCITT Group 3 1D/2D y Group 4, con T.4/T.6 y parámetros PDF.
5. Resolver globals y cadenas de filtros contra el mismo límite.
6. Cerrar matriz con vectores normativos y oráculos diferenciales.

## Riesgo de alcance

La salida de `JBIG2Decode` en PDF es monocroma, mientras T.88 incluye la
extensión de color. El motor interno debe preservar dicha representación para
cumplir el alcance completo acordado; el adaptador PDF valida por separado su
perfil monocromo. JPX/JPEG 2000 también sigue sin decodificar en el despacho
actual y queda registrado como hallazgo de imagen separado hasta que una
decisión posterior amplíe el alcance.
