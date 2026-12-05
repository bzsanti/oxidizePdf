#![cfg(feature = "ocr-vlm")]

use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use oxidize_pdf::text::{
    OcrEngine, OcrError, OcrOptions, OcrProvider, OcrResult, VlmHttpResponse, VlmOcrConfig,
    VlmOcrProvider, VlmTransport,
};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
struct CapturedRequest {
    endpoint: String,
    headers: Vec<(String, String)>,
    body: Value,
    timeout: Duration,
}

struct FakeTransport {
    captured: Arc<Mutex<Vec<CapturedRequest>>>,
    response: Value,
    status: u16,
}

impl VlmTransport for FakeTransport {
    fn post_json(
        &self,
        endpoint: &str,
        headers: &[(&str, &str)],
        body: &[u8],
        timeout: Duration,
    ) -> OcrResult<VlmHttpResponse> {
        self.captured.lock().unwrap().push(CapturedRequest {
            endpoint: endpoint.into(),
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body: serde_json::from_slice(body).unwrap(),
            timeout,
        });
        Ok(VlmHttpResponse {
            status: self.status,
            body: serde_json::to_vec(&self.response).unwrap(),
        })
    }
}

fn fake_transport(
    status: u16,
    response: Value,
) -> (FakeTransport, Arc<Mutex<Vec<CapturedRequest>>>) {
    let captured = Arc::new(Mutex::new(Vec::new()));
    (
        FakeTransport {
            captured: captured.clone(),
            response,
            status,
        },
        captured,
    )
}

// Draw a small bitmap HI with deterministic pixels; the fake transport returns
// the corresponding recognition result, so the test checks image and text paths.
fn known_text_png() -> Vec<u8> {
    let mut image = RgbImage::from_pixel(16, 8, Rgb([255, 255, 255]));
    let h = [0b10001, 0b10001, 0b11111, 0b10001, 0b10001];
    let i = [0b11111, 0b00100, 0b00100, 0b00100, 0b11111];
    for (offset, glyph) in [(0, h), (8, i)] {
        for (y, row) in glyph.into_iter().enumerate() {
            for x in 0..5 {
                if row & (1 << (4 - x)) != 0 {
                    image.put_pixel(offset + x, y as u32 + 1, Rgb([0, 0, 0]));
                }
            }
        }
    }
    let mut output = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(image)
        .write_to(&mut output, ImageFormat::Png)
        .unwrap();
    output.into_inner()
}

fn options() -> OcrOptions {
    OcrOptions {
        min_confidence: 0.0,
        timeout_seconds: 7,
        ..Default::default()
    }
}

#[test]
fn openai_request_carries_exact_png_and_returns_text() {
    let image = known_text_png();
    let (transport, captured) = fake_transport(
        200,
        json!({"choices":[{"finish_reason":"stop","message":{"content":"HI"}}]}),
    );
    let provider = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://vision.example/v1/chat/completions", "vision-model"),
        "test-secret",
        transport,
    )
    .unwrap();
    let result = provider.process_image(&image, &options()).unwrap();
    assert_eq!(result.text, "HI");
    assert_eq!(result.image_dimensions, (16, 8));
    assert_eq!(result.confidence, 0.0);
    assert!(result.fragments.is_empty());
    assert_eq!(provider.engine_type(), OcrEngine::Vlm);

    let requests = captured.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(
        request.endpoint,
        "https://vision.example/v1/chat/completions"
    );
    assert_eq!(request.timeout, Duration::from_secs(7));
    assert!(request
        .headers
        .contains(&("authorization".into(), "Bearer test-secret".into())));
    assert_eq!(request.body["model"], "vision-model");
    assert_eq!(request.body["max_completion_tokens"], 2048);
    let image_url = request.body["messages"][0]["content"][1]["image_url"]["url"]
        .as_str()
        .unwrap();
    let encoded = image_url.strip_prefix("data:image/png;base64,").unwrap();
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap(),
        image
    );
}

#[test]
fn anthropic_request_uses_image_block_and_extracts_text() {
    let image = known_text_png();
    let (transport, captured) = fake_transport(
        200,
        json!({"stop_reason":"end_turn","content":[{"type":"text","text":"H"},{"type":"text","text":"I"}]}),
    );
    let provider = VlmOcrProvider::new(
        VlmOcrConfig::anthropic("https://vision.example/v1/messages", "claude-vision")
            .with_max_output_tokens(99),
        "secret",
        transport,
    )
    .unwrap();
    assert_eq!(
        provider.process_image(&image, &options()).unwrap().text,
        "H\nI"
    );
    let requests = captured.lock().unwrap();
    let request = &requests[0];
    assert!(request
        .headers
        .contains(&("x-api-key".into(), "secret".into())));
    assert!(request
        .headers
        .contains(&("anthropic-version".into(), "2023-06-01".into())));
    assert_eq!(request.body["max_tokens"], 99);
    assert_eq!(
        request.body["messages"][0]["content"][0]["source"]["media_type"],
        "image/png"
    );
    let encoded = request.body["messages"][0]["content"][0]["source"]["data"]
        .as_str()
        .unwrap();
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap(),
        image
    );
}

#[test]
fn jpeg_is_sent_with_matching_media_type() {
    let png = known_text_png();
    let image = image::load_from_memory(&png).unwrap();
    let mut jpeg = Cursor::new(Vec::new());
    image.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
    let jpeg = jpeg.into_inner();
    let (transport, captured) = fake_transport(
        200,
        json!({"choices":[{"finish_reason":"stop","message":{"content":"HI"}}]}),
    );
    let provider = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://vision.example/api", "model"),
        "secret",
        transport,
    )
    .unwrap();
    assert_eq!(
        provider.process_image(&jpeg, &options()).unwrap().text,
        "HI"
    );
    let requests = captured.lock().unwrap();
    let image_url = requests[0].body["messages"][0]["content"][1]["image_url"]["url"]
        .as_str()
        .unwrap();
    let encoded = image_url.strip_prefix("data:image/jpeg;base64,").unwrap();
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap(),
        jpeg
    );
}

#[test]
fn credentials_and_endpoint_fail_closed() {
    let (transport, captured) = fake_transport(200, json!({}));
    let result = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://vision.example/api", "model"),
        "",
        transport,
    );
    assert!(matches!(result, Err(OcrError::AuthenticationError(_))));
    assert!(captured.lock().unwrap().is_empty());

    let (transport, _) = fake_transport(200, json!({}));
    let result = VlmOcrProvider::new(
        VlmOcrConfig::openai("http://vision.example/api", "model"),
        "secret",
        transport,
    );
    assert!(matches!(result, Err(OcrError::Configuration(_))));

    let (transport, _) = fake_transport(200, json!({}));
    let result = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://vision.example/api", "model"),
        "secret\ninjected",
        transport,
    );
    assert!(matches!(result, Err(OcrError::AuthenticationError(_))));

    let (transport, _) = fake_transport(200, json!({}));
    let result = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://vision.example/api", "model"),
        "secret\u{0}injected",
        transport,
    );
    assert!(matches!(result, Err(OcrError::AuthenticationError(_))));

    let (transport, _) = fake_transport(200, json!({}));
    let result = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://", "model"),
        "secret",
        transport,
    );
    assert!(matches!(result, Err(OcrError::Configuration(_))));
}

#[test]
fn confidence_and_image_limits_do_not_send_requests() {
    let image = known_text_png();
    let (transport, captured) = fake_transport(200, json!({}));
    let provider = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://vision.example/api", "model").with_max_image_pixels(100),
        "secret",
        transport,
    )
    .unwrap();
    assert!(matches!(
        provider.process_image(&image, &options()),
        Err(OcrError::InvalidImageData(_))
    ));
    assert!(captured.lock().unwrap().is_empty());

    let (transport, captured) = fake_transport(200, json!({}));
    let provider = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://vision.example/api", "model"),
        "secret",
        transport,
    )
    .unwrap();
    assert!(matches!(
        provider.process_image(&image, &OcrOptions::default()),
        Err(OcrError::LowConfidence(_))
    ));
    assert!(captured.lock().unwrap().is_empty());
}

#[test]
fn authentication_rate_limit_and_truncation_are_errors() {
    let image = known_text_png();
    for (status, response) in [
        (401, json!({})),
        (429, json!({})),
        (
            200,
            json!({"choices":[{"finish_reason":"length","message":{"content":"HI"}}]}),
        ),
    ] {
        let (transport, _) = fake_transport(status, response);
        let provider = VlmOcrProvider::new(
            VlmOcrConfig::openai("https://vision.example/api", "model"),
            "secret",
            transport,
        )
        .unwrap();
        let result = provider.process_image(&image, &options());
        match status {
            401 => assert!(matches!(result, Err(OcrError::AuthenticationError(_)))),
            429 => assert!(matches!(result, Err(OcrError::RateLimitExceeded(_)))),
            _ => assert!(matches!(result, Err(OcrError::ProcessingFailed(_)))),
        }
    }
}

#[test]
fn malformed_image_and_empty_answer_fail_explicitly() {
    let (transport, captured) = fake_transport(200, json!({}));
    let provider = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://vision.example/api", "model"),
        "secret",
        transport,
    )
    .unwrap();
    assert!(matches!(
        provider.process_image(b"not an image", &options()),
        Err(OcrError::InvalidImageData(_))
    ));
    assert!(captured.lock().unwrap().is_empty());

    let (transport, _) = fake_transport(
        200,
        json!({"choices":[{"finish_reason":"stop","message":{"content":" "}}]}),
    );
    let provider = VlmOcrProvider::new(
        VlmOcrConfig::openai("https://vision.example/api", "model"),
        "secret",
        transport,
    )
    .unwrap();
    assert!(matches!(
        provider.process_image(&known_text_png(), &options()),
        Err(OcrError::ProcessingFailed(_))
    ));
}
