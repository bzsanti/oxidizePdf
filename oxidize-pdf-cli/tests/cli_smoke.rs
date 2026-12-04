use oxidize_pdf::parser::PdfReader;
use oxidize_pdf::{Document, Font, Page};
use std::fs;
use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_oxidizePdf"))
}

fn pdf_with_pages(path: &std::path::Path, labels: &[&str]) {
    let mut document = Document::new();
    document.set_title("CLI read test");
    for text in labels {
        let mut page = Page::a4();
        page.text()
            .set_font(Font::Helvetica, 24.0)
            .at(50.0, 750.0)
            .write(text)
            .unwrap();
        document.add_page(page);
    }
    document.save(path).unwrap();
}

fn two_page_pdf(path: &std::path::Path) {
    pdf_with_pages(path, &["First page", "Second page"]);
}

#[test]
fn create_writes_readable_text_without_overwriting_existing_output() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("created.pdf");

    let result = cli()
        .args(["create", "--output"])
        .arg(&output)
        .args(["--text", "Hello, PDF"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    let document = PdfReader::open_document(&output).unwrap();
    assert_eq!(document.page_count().unwrap(), 1);
    let text = document.extract_text().unwrap();
    assert!(
        text[0].text.contains("Hello, PDF"),
        "created text was missing"
    );

    let before = fs::read(&output).unwrap();
    let repeated = cli()
        .args(["create", "--output"])
        .arg(&output)
        .args(["--text", "Replacement"])
        .output()
        .unwrap();
    assert!(!repeated.status.success());
    assert!(String::from_utf8_lossy(&repeated.stderr).contains("already exists"));
    assert_eq!(fs::read(&output).unwrap(), before);
}

#[test]
fn demo_writes_readable_page_and_metadata() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("demo.pdf");

    let result = cli()
        .args(["demo", "--output"])
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    let mut reader = PdfReader::open(&output).unwrap();
    assert_eq!(reader.page_count().unwrap(), 1);
    assert_eq!(
        reader.metadata().unwrap().title.as_deref(),
        Some("oxidizePdf Demo")
    );
}

#[test]
fn info_reports_real_page_count_and_metadata_in_text_and_json() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("two.pdf");
    two_page_pdf(&input);

    let human = cli().arg("info").arg(&input).output().unwrap();
    assert!(
        human.status.success(),
        "{}",
        String::from_utf8_lossy(&human.stderr)
    );
    let human = String::from_utf8(human.stdout).unwrap();
    assert!(human.contains("Pages: 2"));
    assert!(human.contains("Title: CLI read test"));

    let json = cli()
        .arg("info")
        .arg(&input)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        json.status.success(),
        "{}",
        String::from_utf8_lossy(&json.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["pages"], 2);
    assert_eq!(value["title"], "CLI read test");
    assert!(value["version"].is_string());
}

#[test]
fn extract_text_selects_one_based_pages_and_protects_existing_output() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("two.pdf");
    let output = directory.path().join("page.txt");
    two_page_pdf(&input);

    let stdout = cli()
        .arg("extract-text")
        .arg(&input)
        .args(["--pages", "2"])
        .output()
        .unwrap();
    assert!(
        stdout.status.success(),
        "{}",
        String::from_utf8_lossy(&stdout.stderr)
    );
    let text = String::from_utf8(stdout.stdout).unwrap();
    assert!(text.contains("Second page"));
    assert!(!text.contains("First page"));

    let reordered = cli()
        .arg("extract-text")
        .arg(&input)
        .args(["--pages", "2,1"])
        .output()
        .unwrap();
    assert!(reordered.status.success());
    let reordered = String::from_utf8(reordered.stdout).unwrap();
    let second_position = reordered.find("Second page").unwrap();
    let first_position = reordered.find("First page").unwrap();
    assert!(second_position < first_position);

    let file = cli()
        .arg("extract-text")
        .arg(&input)
        .args(["--pages", "1"])
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        file.status.success(),
        "{}",
        String::from_utf8_lossy(&file.stderr)
    );
    let first = fs::read_to_string(&output).unwrap();
    assert!(first.contains("First page"));
    assert!(!first.contains("Second page"));

    let collision = cli()
        .arg("extract-text")
        .arg(&input)
        .args(["--pages", "2"])
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    assert!(!collision.status.success());
    assert_eq!(fs::read_to_string(&output).unwrap(), first);

    let invalid = cli()
        .arg("extract-text")
        .arg(&input)
        .args(["--pages", "3"])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("exceeds document page count 2"));

    let zero = cli()
        .arg("extract-text")
        .arg(&input)
        .args(["--pages", "0"])
        .output()
        .unwrap();
    assert!(!zero.status.success());
    assert!(String::from_utf8_lossy(&zero.stderr).contains("start at 1"));
}

#[test]
fn merge_preserves_inputs_and_rejects_bad_sources_and_existing_output() {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("first.pdf");
    let second = directory.path().join("second.pdf");
    let merged = directory.path().join("merged.pdf");
    two_page_pdf(&first);
    two_page_pdf(&second);
    let first_bytes = fs::read(&first).unwrap();
    let second_bytes = fs::read(&second).unwrap();

    let result = cli()
        .arg("merge")
        .arg(&first)
        .arg(&second)
        .arg("--output")
        .arg(&merged)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let document = PdfReader::open_document(&merged).unwrap();
    assert_eq!(document.page_count().unwrap(), 4);
    let text = document.extract_text().unwrap();
    assert_eq!(text.len(), 4);
    for (page, expected) in
        text.iter()
            .zip(["First page", "Second page", "First page", "Second page"])
    {
        assert!(page.text.contains(expected));
    }
    if let Ok(qpdf) = Command::new("qpdf").arg("--check").arg(&merged).output() {
        assert!(
            qpdf.status.success(),
            "{}",
            String::from_utf8_lossy(&qpdf.stderr)
        );
    }
    assert_eq!(fs::read(&first).unwrap(), first_bytes);
    assert_eq!(fs::read(&second).unwrap(), second_bytes);

    let merged_bytes = fs::read(&merged).unwrap();
    let collision = cli()
        .arg("merge")
        .arg(&first)
        .arg(&second)
        .arg("--output")
        .arg(&merged)
        .output()
        .unwrap();
    assert!(!collision.status.success());
    assert_eq!(fs::read(&merged).unwrap(), merged_bytes);

    let corrupt = directory.path().join("corrupt.pdf");
    let rejected = directory.path().join("rejected.pdf");
    fs::write(&corrupt, b"not a PDF").unwrap();
    let failure = cli()
        .arg("merge")
        .arg(&first)
        .arg(&corrupt)
        .arg("--output")
        .arg(&rejected)
        .output()
        .unwrap();
    assert!(!failure.status.success());
    assert!(!rejected.exists());
    assert_eq!(fs::read(&first).unwrap(), first_bytes);
}

#[test]
fn split_publishes_complete_groups_without_touching_input() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("source.pdf");
    let pages = directory.path().join("pages");
    let grouped = directory.path().join("grouped");
    let grouped_input = directory.path().join("three.pdf");
    two_page_pdf(&input);
    let original = fs::read(&input).unwrap();

    let result = cli()
        .arg("split")
        .arg(&input)
        .arg("--output-dir")
        .arg(&pages)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let first = pages.join("pages-0001-0001.pdf");
    let second = pages.join("pages-0002-0002.pdf");
    for (path, expected) in [(&first, "First page"), (&second, "Second page")] {
        let reader = PdfReader::open_document(path).unwrap();
        assert_eq!(reader.page_count().unwrap(), 1);
        assert!(reader.extract_text().unwrap()[0].text.contains(expected));
        if let Ok(qpdf) = Command::new("qpdf").arg("--check").arg(path).output() {
            assert!(
                qpdf.status.success(),
                "{}",
                String::from_utf8_lossy(&qpdf.stderr)
            );
        }
    }
    assert_eq!(fs::read(&input).unwrap(), original);

    pdf_with_pages(&grouped_input, &["First page", "Second page", "Third page"]);
    let group = cli()
        .arg("split")
        .arg(&grouped_input)
        .arg("--output-dir")
        .arg(&grouped)
        .args(["--group-size", "2"])
        .output()
        .unwrap();
    assert!(
        group.status.success(),
        "{}",
        String::from_utf8_lossy(&group.stderr)
    );
    let group_pdf = grouped.join("pages-0001-0002.pdf");
    let group_reader = PdfReader::open_document(group_pdf).unwrap();
    assert_eq!(group_reader.page_count().unwrap(), 2);
    let group_text = group_reader.extract_text().unwrap();
    assert!(group_text[0].text.contains("First page"));
    assert!(group_text[1].text.contains("Second page"));
    let final_group = grouped.join("pages-0003-0003.pdf");
    let final_reader = PdfReader::open_document(final_group).unwrap();
    assert_eq!(final_reader.page_count().unwrap(), 1);
    assert!(final_reader.extract_text().unwrap()[0]
        .text
        .contains("Third page"));

    let collision = cli()
        .arg("split")
        .arg(&input)
        .arg("--output-dir")
        .arg(&pages)
        .output()
        .unwrap();
    assert!(!collision.status.success());
    assert_eq!(fs::read(&input).unwrap(), original);

    let invalid = cli()
        .arg("split")
        .arg(&input)
        .arg("--output-dir")
        .arg(directory.path().join("invalid"))
        .args(["--group-size", "0"])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
}

#[test]
fn rotate_changes_only_selected_page_and_keeps_original() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("source.pdf");
    let output = directory.path().join("rotated.pdf");
    two_page_pdf(&input);
    let original = fs::read(&input).unwrap();

    let result = cli()
        .arg("rotate")
        .arg(&input)
        .arg("--output")
        .arg(&output)
        .args(["--angle", "90", "--pages", "2"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let document = PdfReader::open_document(&output).unwrap();
    assert_eq!(document.page_count().unwrap(), 2);
    assert_eq!(document.get_page(0).unwrap().rotation, 0);
    assert_eq!(document.get_page(1).unwrap().rotation, 90);
    let text = document.extract_text().unwrap();
    assert!(text[0].text.contains("First page"));
    assert!(text[1].text.contains("Second page"));
    assert_eq!(fs::read(&input).unwrap(), original);
    if let Ok(qpdf) = Command::new("qpdf").arg("--check").arg(&output).output() {
        assert!(
            qpdf.status.success(),
            "{}",
            String::from_utf8_lossy(&qpdf.stderr)
        );
    }
    if let Ok(info) = Command::new("pdfinfo")
        .args(["-f", "1", "-l", "2"])
        .arg(&output)
        .output()
    {
        assert!(info.status.success());
        let report = String::from_utf8(info.stdout).unwrap();
        assert!(
            report.lines().any(|line| {
                line.strip_prefix("Page    1 rot:")
                    .is_some_and(|rotation| rotation.trim() == "0")
            }),
            "{report}"
        );
        assert!(
            report.lines().any(|line| {
                line.strip_prefix("Page    2 rot:")
                    .is_some_and(|rotation| rotation.trim() == "90")
            }),
            "{report}"
        );
    }
    if let Ok(extracted) = Command::new("pdftotext").arg(&output).arg("-").output() {
        assert!(extracted.status.success());
        let text = String::from_utf8(extracted.stdout).unwrap();
        assert!(text.contains("First page") && text.contains("Second page"));
    }

    let collision = cli()
        .arg("rotate")
        .arg(&input)
        .arg("--output")
        .arg(&output)
        .args(["--angle", "180"])
        .output()
        .unwrap();
    assert!(!collision.status.success());

    for (angle, pages) in [("45", "1"), ("90", "3"), ("90", "0")] {
        let failed = cli()
            .arg("rotate")
            .arg(&input)
            .arg("--output")
            .arg(directory.path().join("failed.pdf"))
            .args(["--angle", angle, "--pages", pages])
            .output()
            .unwrap();
        assert!(!failed.status.success());
        assert!(!directory.path().join("failed.pdf").exists());
    }
    assert_eq!(fs::read(&input).unwrap(), original);
}

#[test]
fn file_commands_fail_on_missing_corrupt_and_encrypted_inputs() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing.pdf");
    let corrupt = directory.path().join("corrupt.pdf");
    let encrypted = directory.path().join("encrypted.pdf");
    let good = directory.path().join("good.pdf");
    fs::write(&corrupt, b"not a PDF").unwrap();
    two_page_pdf(&good);
    let mut document = Document::new();
    document.add_page(Page::a4());
    document.encrypt_with_passwords("secret", "owner");
    document.save(&encrypted).unwrap();

    for (index, input) in [&missing, &corrupt, &encrypted].iter().enumerate() {
        let output = directory.path().join(format!("rejected-{index}.pdf"));
        for result in [
            cli().arg("info").arg(input).output().unwrap(),
            cli().arg("extract-text").arg(input).output().unwrap(),
            cli()
                .arg("merge")
                .arg(&good)
                .arg(input)
                .arg("--output")
                .arg(&output)
                .output()
                .unwrap(),
            cli()
                .arg("split")
                .arg(input)
                .arg("--output-dir")
                .arg(directory.path().join(format!("split-{index}")))
                .output()
                .unwrap(),
            cli()
                .arg("rotate")
                .arg(input)
                .arg("--output")
                .arg(&output)
                .args(["--angle", "90"])
                .output()
                .unwrap(),
        ] {
            assert!(!result.status.success(), "input: {}", input.display());
        }
        assert!(!output.exists());
        assert!(!directory.path().join(format!("split-{index}")).exists());
    }
}
