//! OCR through a caller-supplied HTTP transport and a vision language model.
//! The transport owns HTTPS validation, timeouts, and redirects. It must not
//! forward credentials to redirects or log credentials and image bodies.

use std::io::{Cursor, Read};
use std::time::{Duration, Instant};

use base64::Engine as _;
use image::{ImageFormat as EncodedFormat, ImageReader};
use serde_json::{json, Value};
use url::Url;
use zeroize::Zeroizing;

use crate::graphics::ImageFormat;
use crate::text::{
    OcrCoordinateSpace, OcrEngine, OcrError, OcrOptions, OcrProcessingResult, OcrProvider,
    OcrResult,
};

/// Wire format of the configured VLM endpoint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VlmProtocol {
    /// OpenAI-compatible Chat Completions.
    OpenAiChatCompletions,
    /// Anthropic-compatible Messages.
    AnthropicMessages,
}

/// HTTP response from a VLM endpoint.
pub struct VlmHttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// Response stream. Implementations should avoid buffering it in memory.
    pub body: Box<dyn Read + Send>,
}

/// Synchronous HTTP boundary. Implementations must verify HTTPS certificates,
/// honor the timeout and response limit, and not forward credentials on redirects.
pub trait VlmTransport: Send + Sync {
    /// Send JSON to the configured endpoint.
    fn post_json(
        &self,
        endpoint: &str,
        headers: &[(&str, &str)],
        body: &[u8],
        timeout: Duration,
        max_response_bytes: usize,
    ) -> OcrResult<VlmHttpResponse>;
}

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// Endpoint, model, protocol, and resource limits.
#[derive(Clone, Debug)]
pub struct VlmOcrConfig {
    endpoint: String,
    model: String,
    protocol: VlmProtocol,
    max_output_tokens: u32,
    max_image_bytes: usize,
    max_image_pixels: u64,
}

impl VlmOcrConfig {
    /// Configure an OpenAI-compatible chat completions endpoint.
    pub fn openai(endpoint: impl Into<String>, model: impl Into<String>) -> Self {
        Self::new(endpoint, model, VlmProtocol::OpenAiChatCompletions)
    }

    /// Configure an Anthropic-compatible messages endpoint.
    pub fn anthropic(endpoint: impl Into<String>, model: impl Into<String>) -> Self {
        Self::new(endpoint, model, VlmProtocol::AnthropicMessages)
    }

    fn new(endpoint: impl Into<String>, model: impl Into<String>, protocol: VlmProtocol) -> Self {
        Self {
            endpoint: endpoint.into(),
            model: model.into(),
            protocol,
            max_output_tokens: 2048,
            max_image_bytes: 20 * 1024 * 1024,
            max_image_pixels: 40_000_000,
        }
    }

    /// Configured HTTPS endpoint.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Configured model name.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Configured wire protocol.
    pub fn protocol(&self) -> VlmProtocol {
        self.protocol
    }

    /// Limit output tokens.
    pub fn with_max_output_tokens(mut self, count: u32) -> Self {
        self.max_output_tokens = count;
        self
    }

    /// Limit encoded image bytes.
    pub fn with_max_image_bytes(mut self, count: usize) -> Self {
        self.max_image_bytes = count;
        self
    }

    /// Limit decoded image area in pixels.
    pub fn with_max_image_pixels(mut self, count: u64) -> Self {
        self.max_image_pixels = count;
        self
    }

    fn validate(&self) -> OcrResult<()> {
        let endpoint = Url::parse(&self.endpoint).map_err(|_| {
            OcrError::Configuration("VLM endpoint must be a valid HTTPS URL".into())
        })?;
        if endpoint.scheme() != "https"
            || endpoint.host_str().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.fragment().is_some()
        {
            return Err(OcrError::Configuration(
                "VLM endpoint must be HTTPS without userinfo or a fragment".into(),
            ));
        }
        if self.model.trim().is_empty()
            || self.max_output_tokens == 0
            || self.max_image_bytes == 0
            || self.max_image_pixels == 0
        {
            return Err(OcrError::Configuration(
                "VLM model and resource limits must be nonempty".into(),
            ));
        }
        Ok(())
    }
}

/// OCR adapter for vision language models.
///
/// The response is whole-image text. The APIs do not return calibrated OCR
/// confidence or pixel bounds. Confidence is zero and fragments are empty.
/// Set the OCR minimum confidence to zero explicitly. Preprocess and crop
/// images before sending them. Image bytes leave the host for the configured
/// external service. Because the result has no positioned words,
/// `PdfOcrConverter` cannot build a searchable text layer from this provider.
pub struct VlmOcrProvider<T: VlmTransport> {
    config: VlmOcrConfig,
    api_key: Zeroizing<String>,
    transport: T,
}

impl<T: VlmTransport> VlmOcrProvider<T> {
    /// Construct a provider; missing credentials fail before any request.
    pub fn new(config: VlmOcrConfig, api_key: impl Into<String>, transport: T) -> OcrResult<Self> {
        config.validate()?;
        let api_key = Zeroizing::new(api_key.into());
        if api_key.trim().is_empty()
            || api_key
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
        {
            return Err(OcrError::AuthenticationError(
                "VLM API key is required".into(),
            ));
        }
        Ok(Self {
            config,
            api_key,
            transport,
        })
    }

    /// Get the nonsecret configuration.
    pub fn config(&self) -> &VlmOcrConfig {
        &self.config
    }

    fn inspect_image(&self, image_data: &[u8]) -> OcrResult<(&'static str, (u32, u32))> {
        if image_data.len() > self.config.max_image_bytes {
            return Err(OcrError::InvalidImageData(
                "image exceeds byte limit".into(),
            ));
        }
        let reader = ImageReader::new(Cursor::new(image_data))
            .with_guessed_format()
            .map_err(|_| OcrError::InvalidImageData("unknown image format".into()))?;
        let (mime, format) = match reader.format() {
            Some(EncodedFormat::Png) => ("image/png", EncodedFormat::Png),
            Some(EncodedFormat::Jpeg) => ("image/jpeg", EncodedFormat::Jpeg),
            _ => {
                return Err(OcrError::InvalidImageData(
                    "VLM OCR accepts PNG and JPEG only".into(),
                ))
            }
        };
        let dimensions = reader
            .into_dimensions()
            .map_err(|_| OcrError::InvalidImageData("invalid image dimensions".into()))?;
        if dimensions.0 == 0
            || dimensions.1 == 0
            || u64::from(dimensions.0) * u64::from(dimensions.1) > self.config.max_image_pixels
        {
            return Err(OcrError::InvalidImageData(
                "image exceeds pixel limit".into(),
            ));
        }
        image::load_from_memory_with_format(image_data, format)
            .map_err(|_| OcrError::InvalidImageData("corrupt image data".into()))?;
        Ok((mime, dimensions))
    }

    fn request_body(&self, image_data: &[u8], mime: &str, language: &str) -> Vec<u8> {
        let encoded = base64::engine::general_purpose::STANDARD.encode(image_data);
        let prompt = format!(
            "Transcribe all visible text in this image. Preserve reading order and line breaks. \
             Return only the transcription. Requested language: {language}."
        );
        let request = match self.config.protocol {
            VlmProtocol::OpenAiChatCompletions => json!({
                "model": self.config.model,
                "max_completion_tokens": self.config.max_output_tokens,
                "messages": [{"role": "user", "content": [
                    {"type": "text", "text": prompt},
                    {"type": "image_url", "image_url": {
                        "url": format!("data:{mime};base64,{encoded}")
                    }}
                ]}]
            }),
            VlmProtocol::AnthropicMessages => json!({
                "model": self.config.model,
                "max_tokens": self.config.max_output_tokens,
                "messages": [{"role": "user", "content": [
                    {"type": "image", "source": {
                        "type": "base64", "media_type": mime, "data": encoded
                    }},
                    {"type": "text", "text": prompt}
                ]}]
            }),
        };
        serde_json::to_vec(&request).expect("serializing JSON values cannot fail")
    }

    fn parse_response(&self, response: VlmHttpResponse) -> OcrResult<String> {
        match response.status {
            401 | 403 => {
                return Err(OcrError::AuthenticationError(
                    "VLM rejected credentials".into(),
                ))
            }
            429 => return Err(OcrError::RateLimitExceeded("VLM rate limit".into())),
            500..=599 => return Err(OcrError::NetworkError("VLM server error".into())),
            200..=299 => {}
            _ => return Err(OcrError::ProcessingFailed("VLM rejected request".into())),
        }
        let mut body = Vec::new();
        response
            .body
            .take((MAX_RESPONSE_BYTES + 1) as u64)
            .read_to_end(&mut body)
            .map_err(|_| OcrError::NetworkError("could not read VLM response".into()))?;
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(OcrError::ProcessingFailed(
                "VLM response exceeds 1 MiB".into(),
            ));
        }
        let value: Value = serde_json::from_slice(&body)
            .map_err(|_| OcrError::ProcessingFailed("VLM returned invalid JSON".into()))?;
        let text = match self.config.protocol {
            VlmProtocol::OpenAiChatCompletions => {
                let choice = value["choices"]
                    .as_array()
                    .and_then(|choices| choices.first())
                    .ok_or_else(|| OcrError::ProcessingFailed("VLM returned no choice".into()))?;
                if choice["finish_reason"] != "stop" {
                    return Err(OcrError::ProcessingFailed(
                        "VLM response was incomplete".into(),
                    ));
                }
                let message = &choice["message"];
                if message["refusal"].as_str().is_some()
                    || message["content"]
                        .as_array()
                        .is_some_and(|parts| parts.iter().any(|part| part["type"] == "refusal"))
                {
                    return Err(OcrError::ProcessingFailed("VLM refused the request".into()));
                }
                if let Some(text) = message["content"].as_str() {
                    text.to_owned()
                } else {
                    let parts = message["content"].as_array().ok_or_else(|| {
                        OcrError::ProcessingFailed("VLM returned no text content".into())
                    })?;
                    let mut text = String::new();
                    for part in parts {
                        if part["type"] != "text" {
                            return Err(OcrError::ProcessingFailed(
                                "VLM returned unsupported content".into(),
                            ));
                        }
                        text.push_str(part["text"].as_str().ok_or_else(|| {
                            OcrError::ProcessingFailed("VLM returned malformed text".into())
                        })?);
                    }
                    text
                }
            }
            VlmProtocol::AnthropicMessages => {
                if value["stop_reason"] != "end_turn" {
                    return Err(OcrError::ProcessingFailed(
                        "VLM response was incomplete".into(),
                    ));
                }
                let parts = value["content"]
                    .as_array()
                    .ok_or_else(|| OcrError::ProcessingFailed("VLM returned no content".into()))?;
                let blocks: Vec<&str> = parts
                    .iter()
                    .filter(|part| part["type"] == "text")
                    .filter_map(|part| part["text"].as_str())
                    .collect();
                if blocks.is_empty() {
                    return Err(OcrError::ProcessingFailed("VLM returned no text".into()));
                }
                blocks.concat()
            }
        };
        if text.trim().is_empty() {
            return Err(OcrError::ProcessingFailed("VLM returned empty text".into()));
        }
        Ok(text)
    }
}

impl<T: VlmTransport> OcrProvider for VlmOcrProvider<T> {
    fn coordinate_space(&self) -> OcrCoordinateSpace {
        OcrCoordinateSpace::ImagePixels
    }

    fn supported_formats(&self) -> Vec<ImageFormat> {
        vec![ImageFormat::Png, ImageFormat::Jpeg]
    }

    fn engine_name(&self) -> &str {
        "vlm"
    }

    fn engine_type(&self) -> OcrEngine {
        OcrEngine::Vlm
    }

    fn process_image(
        &self,
        image_data: &[u8],
        options: &OcrOptions,
    ) -> OcrResult<OcrProcessingResult> {
        if !options.min_confidence.is_finite() || options.min_confidence < 0.0 {
            return Err(OcrError::Configuration("invalid OCR confidence".into()));
        }
        if options.min_confidence > 0.0 {
            return Err(OcrError::LowConfidence(
                "VLM OCR has no calibrated confidence; set min_confidence to zero".into(),
            ));
        }
        if options.timeout_seconds == 0 {
            return Err(OcrError::Configuration("invalid OCR timeout".into()));
        }
        if options.regions.is_some() {
            return Err(OcrError::Configuration(
                "VLM OCR requires pre-cropped region images".into(),
            ));
        }
        let (mime, dimensions) = self.inspect_image(image_data)?;
        let body = self.request_body(image_data, mime, &options.language);
        let auth = Zeroizing::new(format!("Bearer {}", self.api_key.as_str()));
        let headers = match self.config.protocol {
            VlmProtocol::OpenAiChatCompletions => vec![
                ("content-type", "application/json"),
                ("authorization", auth.as_str()),
            ],
            VlmProtocol::AnthropicMessages => vec![
                ("content-type", "application/json"),
                ("x-api-key", self.api_key.as_str()),
                ("anthropic-version", "2023-06-01"),
            ],
        };
        let start = Instant::now();
        let response = self.transport.post_json(
            &self.config.endpoint,
            &headers,
            &body,
            Duration::from_secs(u64::from(options.timeout_seconds)),
            MAX_RESPONSE_BYTES,
        )?;
        let text = self.parse_response(response)?;
        Ok(OcrProcessingResult::new(
            text,
            0.0,
            Vec::new(),
            start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
            self.engine_name().into(),
            options.language.clone(),
            dimensions,
        ))
    }
}
