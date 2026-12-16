use oxidize_pdf::pipeline::{
    Element, ElementBBox, ElementData, ElementMetadata, KeyValueElementData, SemanticChunkConfig,
    SemanticChunker, TableElementData,
};

fn para(text: &str, page: u32, y: f64) -> Element {
    Element::Paragraph(ElementData {
        text: text.to_string(),
        metadata: ElementMetadata {
            page,
            bbox: ElementBBox::new(50.0, y, 500.0, 12.0),
            ..Default::default()
        },
    })
}

fn title(text: &str, page: u32, y: f64) -> Element {
    Element::Title(ElementData {
        text: text.to_string(),
        metadata: ElementMetadata {
            page,
            bbox: ElementBBox::new(50.0, y, 500.0, 24.0),
            ..Default::default()
        },
    })
}

fn key_value() -> Element {
    Element::KeyValue(KeyValueElementData {
        key: "https".into(),
        value: "//example.com/verify".into(),
        metadata: ElementMetadata::default(),
    })
}

// --- Step 5.1: Config ---

#[test]
fn test_semantic_chunk_config_defaults() {
    let cfg = SemanticChunkConfig::default();
    assert_eq!(cfg.max_tokens, 512);
    assert_eq!(cfg.overlap_tokens, 50);
    assert!(cfg.respect_element_boundaries);
}

#[test]
fn test_semantic_chunk_config_builder() {
    let cfg = SemanticChunkConfig::new(1024).with_overlap(100);
    assert_eq!(cfg.max_tokens, 1024);
    assert_eq!(cfg.overlap_tokens, 100);
}

// --- Step 5.2: Chunking respects boundaries ---

#[test]
fn test_semantic_chunk_title_not_split() {
    let elements = vec![
        title("Introduction", 0, 750.0),
        para(&"word ".repeat(200), 0, 700.0), // ~200 tokens
    ];

    let chunks =
        SemanticChunker::new(SemanticChunkConfig::new(100).with_overlap(0)).chunk(&elements);

    // Title should be entirely in first chunk, not split
    assert!(!chunks.is_empty());
    assert!(chunks[0].text().contains("Introduction"));
}

#[test]
fn test_semantic_chunk_table_stays_whole() {
    let elements = vec![
        para("Before table.", 0, 750.0),
        Element::Table(TableElementData::new(
            vec![
                vec!["A".into(), "B".into()],
                vec!["1".into(), "2".into()],
                vec!["3".into(), "4".into()],
            ],
            ElementMetadata {
                page: 0,
                bbox: ElementBBox::new(50.0, 600.0, 400.0, 100.0),
                ..Default::default()
            },
        )),
        para("After table.", 0, 450.0),
    ];

    let chunks =
        SemanticChunker::new(SemanticChunkConfig::new(50).with_overlap(0)).chunk(&elements);

    // Table should appear in exactly one chunk
    let table_chunks: Vec<_> = chunks
        .iter()
        .filter(|c| c.elements().iter().any(|e| matches!(e, Element::Table(_))))
        .collect();
    assert_eq!(table_chunks.len(), 1);
}

#[test]
fn test_oversized_key_value_keeps_key_and_value() {
    let chunks =
        SemanticChunker::new(SemanticChunkConfig::new(1).with_overlap(0)).chunk(&[key_value()]);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].text(), "https: //example.com/verify");
    assert!(matches!(chunks[0].elements(), [Element::KeyValue(_)]));
    assert!(chunks[0].is_oversized());
}

#[cfg(feature = "tiktoken")]
#[test]
fn test_exact_counter_does_not_corrupt_oversized_key_value() {
    use oxidize_pdf::pipeline::TiktokenCounter;
    use std::sync::Arc;

    let chunks = SemanticChunker::new(SemanticChunkConfig::new(4).with_overlap(0))
        .with_token_counter(Arc::new(TiktokenCounter::cl100k_base()))
        .chunk(&[key_value()]);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].text(), "https: //example.com/verify");
    assert_eq!(chunks[0].token_estimate(), 7);
    assert!(chunks[0].is_oversized());
}

#[test]
fn test_key_value_boundary_policy_keeps_all_content() {
    let elements = [para("before", 0, 700.0), key_value()];
    let config = SemanticChunkConfig::new(1).with_overlap(0);
    let separate = SemanticChunker::new(config.clone()).chunk(&elements);
    assert_eq!(separate.len(), 2);
    assert_eq!(separate[0].text(), "before");
    assert_eq!(separate[1].text(), "https: //example.com/verify");
    assert!(separate[1].is_oversized());

    let joined = SemanticChunker::new(SemanticChunkConfig {
        respect_element_boundaries: false,
        ..config
    })
    .chunk(&elements);
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].text(), "before\nhttps: //example.com/verify");
    assert!(joined[0].is_oversized());
}

#[test]
fn test_oversized_paragraph_keeps_url_and_decimal_punctuation() {
    for text in ["Open https://example.com/verify", "rate 3.14"] {
        let chunks = SemanticChunker::new(SemanticChunkConfig::new(1).with_overlap(0))
            .chunk(&[para(text, 0, 700.0)]);
        assert_eq!(chunks.len(), 1, "{text}");
        assert_eq!(chunks[0].text(), text);
        assert!(chunks[0].is_oversized());
    }
}

#[test]
fn test_sentence_boundary_includes_closing_quote() {
    let chunks = SemanticChunker::new(SemanticChunkConfig::new(3).with_overlap(0)).chunk(&[para(
        "He said \"Hi.\" Next.",
        0,
        700.0,
    )]);
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0].text(), "He said \"Hi.\"");
    assert_eq!(chunks[1].text(), "Next.");
}

#[test]
fn test_semantic_chunk_large_table_allowed_to_overflow() {
    let big_table = Element::Table(TableElementData::new(
        (0..50)
            .map(|i| vec![format!("cell_{}_0", i), format!("cell_{}_1", i)])
            .collect(),
        ElementMetadata {
            page: 0,
            bbox: ElementBBox::new(50.0, 100.0, 400.0, 500.0),
            ..Default::default()
        },
    ));

    let chunks =
        SemanticChunker::new(SemanticChunkConfig::new(20).with_overlap(0)).chunk(&[big_table]);

    // Table gets its own chunk even though > max_tokens
    assert_eq!(chunks.len(), 1);
    assert!(chunks[0].is_oversized());
}

#[test]
fn test_semantic_chunk_paragraph_split_at_sentence() {
    let long_text = "First sentence here. Second sentence here. Third sentence here. Fourth sentence here. Fifth sentence here.";
    let elements = vec![para(long_text, 0, 700.0)];

    let chunks = SemanticChunker::new(SemanticChunkConfig::new(5).with_overlap(0)).chunk(&elements);

    // Should split into multiple chunks
    assert!(chunks.len() > 1);
    // Each chunk text should end at a sentence boundary (period + space or end of string)
    for chunk in &chunks {
        let text = chunk.text();
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            assert!(
                trimmed.ends_with('.') || trimmed.ends_with('!') || trimmed.ends_with('?'),
                "Chunk should end at sentence boundary: {:?}",
                trimmed
            );
        }
    }
}

#[test]
fn test_semantic_chunk_preserves_metadata() {
    let elements = vec![
        title("Chapter 1", 0, 750.0),
        para("Body text on page 0.", 0, 700.0),
        para("Body text on page 1.", 1, 700.0),
    ];

    let chunks =
        SemanticChunker::new(SemanticChunkConfig::new(512).with_overlap(0)).chunk(&elements);

    // Single chunk should span pages 0 and 1
    assert_eq!(chunks.len(), 1);
    let pages = chunks[0].page_numbers();
    assert!(pages.contains(&0));
    assert!(pages.contains(&1));
}

// --- Step 5.3: SemanticChunk output ---

#[test]
fn test_semantic_chunk_has_elements() {
    let elements = vec![
        title("Heading", 0, 750.0),
        para("Paragraph text.", 0, 700.0),
    ];

    let chunks = SemanticChunker::default().chunk(&elements);

    assert!(!chunks.is_empty());
    for chunk in &chunks {
        assert!(!chunk.elements().is_empty());
        assert!(!chunk.text().is_empty());
        assert!(chunk.token_estimate() > 0);
    }
}

#[test]
fn test_semantic_chunk_text_concatenation() {
    let elements = vec![title("Title", 0, 750.0), para("Body.", 0, 700.0)];

    let chunks =
        SemanticChunker::new(SemanticChunkConfig::new(512).with_overlap(0)).chunk(&elements);

    assert_eq!(chunks.len(), 1);
    let text = chunks[0].text();
    assert!(text.contains("Title"));
    assert!(text.contains("Body."));
}

#[test]
fn test_semantic_chunk_overlap_tokens() {
    // Create 3 elements that will each go into their own chunk when max_tokens is small
    let elements = vec![
        para(&"alpha ".repeat(10), 0, 750.0), // ~10 tokens
        para(&"beta ".repeat(10), 0, 700.0),  // ~10 tokens
        para(&"gamma ".repeat(10), 0, 650.0), // ~10 tokens
    ];

    let chunks_no_overlap =
        SemanticChunker::new(SemanticChunkConfig::new(12).with_overlap(0)).chunk(&elements);

    let chunks_with_overlap =
        SemanticChunker::new(SemanticChunkConfig::new(12).with_overlap(5)).chunk(&elements);

    // With overlap, the last elements of chunk N should appear at the start of chunk N+1
    assert!(
        chunks_no_overlap.len() >= 2,
        "Need at least 2 chunks to test overlap, got {}",
        chunks_no_overlap.len()
    );
    assert!(
        chunks_with_overlap.len() >= 2,
        "Need at least 2 chunks with overlap, got {}",
        chunks_with_overlap.len()
    );

    // Whole ten-token elements cannot fit a five-token overlap allowance or
    // the next twelve-token chunk. Keeping them would silently exceed both.
    assert_eq!(chunks_with_overlap.len(), chunks_no_overlap.len());
    for (with, without) in chunks_with_overlap.iter().zip(&chunks_no_overlap) {
        assert_eq!(with.text(), without.text());
        assert!(with.token_estimate() <= 12);
        assert!(!with.is_oversized());
    }
}
