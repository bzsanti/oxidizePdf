# Vision-language-model OCR

The optional Cargo feature ocr-vlm adds VlmOcrProvider, which implements
OcrProvider for OpenAI-compatible Chat Completions and Anthropic-compatible
Messages endpoints. The caller selects the exact HTTPS endpoint and model.
PNG and JPEG images are accepted. The adapter sends the image to the selected
service and returns the transcription as whole-image text.

The request shapes follow the current
[OpenAI image-input guide](https://developers.openai.com/api/docs/guides/images-vision)
and [Anthropic vision guide](https://platform.claude.com/docs/en/build-with-claude/vision).

The application must supply a synchronous VlmTransport implementation. It
receives the endpoint, headers, JSON body and timeout and returns an HTTP status
and response body. The transport must validate server certificates, enforce
the timeout, avoid forwarding credentials on redirects, and limit response
bytes. This boundary lets applications use their existing HTTP client without
adding native TLS code to oxidize-pdf.

Construct a VlmOcrConfig with openai(endpoint, model) or
anthropic(endpoint, model), then call VlmOcrProvider::new(config, key, transport).
Set OcrOptions::min_confidence to 0 explicitly before calling process_image.
The key is required; non-HTTPS endpoints are rejected before sending a request.
HTTP 401/403 and 429 produce authentication and rate-limit errors. Truncated,
malformed or empty responses fail explicitly.

These APIs do not supply calibrated OCR confidence or pixel bounds. The
adapter therefore reports confidence 0 and no fragments. A positive
min_confidence returns an error rather than silently treating a model answer
as high confidence. Image preprocessing and region cropping must happen
before the call. Remote recognition can expose document contents to the
selected provider; callers control when to use it.

Because the response has no positioned words, PdfOcrConverter rejects it
instead of reporting a searchable PDF without a text layer. OCRia-nano-1 is a
local LiteParse OCR backend with a different integration path; it does not use
this VLM endpoint protocol.

The mock-transport tests verify request image bytes, text extraction,
authentication and failure behavior without calling a remote service. They do
not measure recognition accuracy. Native extraction and OmniDocBench results
remain separate from this opt-in path.
