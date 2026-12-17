# Revisión #642 — ruta de destinatarios sobre la cadena rsa 0.10

Fecha: 2026-12-16 · Rama: `feat/recipient-encryption` · Base `develop 20c5789c` (incluye #905/#914)
Código revisado: `oxidize-pdf-core/src/encryption/recipient.rs` (524 líneas), más los puntos
tocados en `parser/encryption_handler.rs`, `parser/reader.rs` y `writer/pdf_writer/mod.rs`.

Reemplaza la parte criptográfica de `2026-09-29-issue-642-review.md`, que revisó `recipient.rs`
contra `rsa 0.9.10`: ese código ya no existe (port `ecd584a6`).

## Qué se verificó ejecutando

| Comprobación | Resultado |
|---|---|
| `cargo test --features "signatures,recipient-encryption" --lib bound_tests` | 3 pasan |
| `cargo test --test recipient_encryption_test` | 9 pasan, incluidos fixtures independientes de pyHanko y las dos claves |
| `cargo test --lib encryption::` | 287 pasan |
| `cargo tree --edges normal,build -i cc` con la feature | vacío: sin compilador C en el grafo de producto |
| `cargo audit --no-fetch` sobre el lock | RUSTSEC-2023-0071 ausente. Quedan RUSTSEC-2026-0620 (`curve25519-dalek 4.1.3` vía `ed25519-dalek`, dentro de `oxidize-webpki 0.2`) y otras, registradas en #906 |

## Propiedades confirmadas en el diseño

- **Recuperación con cegamiento**: `key.decrypt_blinded(&mut SysRng, Oaep::<Sha256>::new(), …)` (`:405`), no `decrypt`.
- **Sin oráculo en el texto de error**: el fallo de OAEP (`:410`) y el de unpadding CBC (`:430`) producen el mismo mensaje, `"recipient key recovery failed"`. Verificado con test nuevo que muta el `enc_key` de 256 bytes y el contenido de 32 bytes y compara mensajes. Ninguno menciona "padding".
- **Límites antes del análisis**: `MAX_DER = 65536` por contenedor y por certificado (`:83`, `:449`), clave privada ≤ 16 KiB, módulo 2048–4096 bits **medido sobre el DER antes** de construir el entero (`:381`), `MAX_RECIPIENTS = 32` en escritura y lectura. Test nuevo: `oversized_certificate_and_private_key_are_rejected_before_parsing`, `oversized_container_and_recipient_count_are_bounded_on_read`.
- **Perfil cerrado**: `envelope()` rechaza versión ≠ V0, `originatorInfo`, `unprotectedAttrs`, `content_type ≠ data`, `CFM ≠ AESV3`, IV ≠ 16 bytes, ciphertext ≠ 32 bytes, `rid` que no sea issuer/serial, y compara campo a campo los parámetros OAEP (hash, MGF1, `p_source`) contra SHA-256/MGF1-SHA-256/etiqueta vacía.
- **Gestión de material sensible**: semilla, CEK, búfer de payload y salida del CSPRNG en `Zeroizing`. El IV no: no es secreto.
- **Coherencia certificado/clave** exigida (`key.to_public_key() != public`, `:390`) y tamaño del `enc_key` igual al módulo (`:401`). Detectado por la mutación `retain-old-key` del 16-dic.
- **Clave de fichero derivada del contenido**: `SHA-256(seed ‖ todos los contenedores)`, así que alterar el conjunto de destinatarios cambia la clave y el documento no se abre.

## Hallazgos

1. **Resuelto por esta revisión**: el texto de documentación seguía afirmando que la advisory estaba sin arreglar. Corregido en el rustdoc del módulo y en `docs/CLAIMS.md`.
2. **Cobertura de límites inexistente** (arreglada aquí): `MAX_DER`, tope de clave privada, `MAX_RECIPIENTS` en lectura y la uniformidad del mensaje de fallo no tenían ningún test. Añadidos tres tests en el módulo, que es el único sitio donde son construibles: `RecipientState` y `unlock` son `pub(crate)`, así que **la API pública no permite colocar un contenedor CMS válido con la clave envuelta corrupta**. Consecuencia: esa propiedad no es verificable por un consumidor externo; queda cubierta como test de unidad.
3. **Mensajes de error reutilizados**: `der_err` ("invalid DER structure") se aplica a fallos que no son DER — por ejemplo la inicialización del cifrador AES en `:194-195`. Sin impacto de seguridad (longitudes ya validadas), pero confunde al depurar. Menor.
4. **Rama muerta**: en `:434`, `payload[20..24].try_into().map_err(der_err)` es infalible porque `payload.len() == 24` se comprueba justo antes. Inofensivo.
5. **No verificado aquí**: ausencia de canales laterales de temporización. Que rsa 0.10 declare mitigaciones constant-time y que se use `decrypt_blinded` es la mitigación documentada aguas arriba, pero **no se midió nada**: sin instrumentación de tiempos ni análisis de variables secretas, esto no constituye el "conclusive independent assessment" que pide #642.
6. **Límites del perfil, confirmados como reales**: `encryptedContent` no lleva MAC; bit 13 del campo `P` permite explícitamente la ausencia de MAC del PDF; no hay validación de cadena ni revocación (`suitable()` comprueba validez y KeyUsage si existen, y lo comenta); la imposición de permisos depende del lector.

## Estado del criterio 8 de #642

Parcialmente: el pase enfocado está hecho y sus huecos de test, cerrados. Falta la parte que
define "acceptance": una evaluación **independiente** de la ruta de clave privada que no puede
sustituirse por esta revisión, más decidir si el crate expone o no `RecipientState` para que un
consumidor pueda auditar ese comportamiento desde fuera.

Mientras tanto: sigue sin aprobarse uso soportado, el PR permanece en draft y no se declara la
capacidad en README.
