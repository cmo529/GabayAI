use std::io::{Cursor, Write};

use app::models::{Deck, DeckStatus, Flashcard, QuizQuestion, Source, SourceKind, User};
use app::services::DocumentParserService;
use app::services::document_parser::DocumentParseError;
use app::workflows::GenerateStudyDeck;
use laravel::http::client::{self, Attachment};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{broadcast, storage, workflow};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn build_zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let cursor = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(cursor);
    let options = SimpleFileOptions::default();

    for (name, content) in entries {
        writer.start_file(*name, options).expect("start zip entry");
        writer.write_all(content).expect("write zip entry");
    }

    writer.finish().expect("finish zip").into_inner()
}

fn ppt_record(ver_instance: u16, rec_type: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&ver_instance.to_le_bytes());
    out.extend_from_slice(&rec_type.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn utf16le_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn build_sample_docx() -> Vec<u8> {
    let document_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:r><w:t>Operating Systems &amp; Memory &#x2014; Overview</w:t></w:r>
      <w:del><w:r><w:delText>Deleted Draft Text</w:delText></w:r></w:del>
    </w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Mechanism</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Purpose</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Paging</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Avoids external fragmentation</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;

    let footnotes_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:footnote w:type="separator" w:id="-1">
    <w:p><w:r><w:t>Separator should be ignored</w:t></w:r></w:p>
  </w:footnote>
  <w:footnote w:id="1">
    <w:p><w:r><w:t>TLB caches recent virtual-to-physical translations.</w:t></w:r></w:p>
  </w:footnote>
</w:footnotes>"#;

    build_zip_bytes(&[
        ("word/document.xml", document_xml.as_bytes()),
        ("word/footnotes.xml", footnotes_xml.as_bytes()),
    ])
}

fn build_sample_pptx() -> Vec<u8> {
    let presentation_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId2"/>
    <p:sldId id="257" r:id="rId1"/>
    <p:sldId id="258" r:id="rId3"/>
  </p:sldIdLst>
</p:presentation>"#;

    let pres_rels_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide10.xml"/>
</Relationships>"#;

    let slide2_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:txBody>
      <a:p><a:r><a:t>First Ordered Slide: TCP Handshake</a:t></a:r></a:p>
      <a:p><a:fld id="{1111}" type="slidenum"><a:t>99</a:t></a:fld></a:p>
    </p:txBody></p:sp>
    <p:graphicFrame><a:graphic><a:graphicData><a:tbl>
      <a:tr>
        <a:tc><a:txBody><a:p><a:r><a:t>Step</a:t></a:r></a:p></a:txBody></a:tc>
        <a:tc><a:txBody><a:p><a:r><a:t>Flag</a:t></a:r></a:p></a:txBody></a:tc>
      </a:tr>
      <a:tr>
        <a:tc><a:txBody><a:p><a:r><a:t>1</a:t></a:r></a:p></a:txBody></a:tc>
        <a:tc><a:txBody><a:p><a:r><a:t>SYN</a:t></a:r></a:p></a:txBody></a:tc>
      </a:tr>
    </a:tbl></a:graphicData></a:graphic></p:graphicFrame>
  </p:spTree></p:cSld>
</p:sld>"#;

    let slide2_rels_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/>
</Relationships>"#;

    let notes1_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
         xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Slide Number"/><p:nvPr><p:ph type="sldNum"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>1</a:t></a:r></a:p></p:txBody>
    </p:sp>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="3" name="Notes"/><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>Explain why SYN-ACK acknowledges the client ISN.</a:t></a:r></a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:notes>"#;

    let slide1_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:txBody><a:p><a:r><a:t>Second Ordered Slide: UDP Basics</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#;

    let slide10_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:txBody><a:p><a:r><a:t>Third Ordered Slide: QUIC Overview</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#;

    build_zip_bytes(&[
        ("ppt/presentation.xml", presentation_xml.as_bytes()),
        ("ppt/_rels/presentation.xml.rels", pres_rels_xml.as_bytes()),
        ("ppt/slides/slide1.xml", slide1_xml.as_bytes()),
        ("ppt/slides/slide2.xml", slide2_xml.as_bytes()),
        ("ppt/slides/_rels/slide2.xml.rels", slide2_rels_xml.as_bytes()),
        ("ppt/slides/slide10.xml", slide10_xml.as_bytes()),
        ("ppt/notesSlides/notesSlide1.xml", notes1_xml.as_bytes()),
    ])
}

fn build_sample_ppt() -> Vec<u8> {
    let master_atom = ppt_record(0x0000, 0x0FA0, &utf16le_bytes("Click to edit Master title style"));
    let master_container = ppt_record(0x000F, 0x03F8, &master_atom);

    let slide_utf16 = ppt_record(0x0000, 0x0FA0, &utf16le_bytes("Legacy Slide: Virtual Memory"));
    // CP1252 bytes: "Pages " + 0x96 (en-dash) + " " + 0x93 + "frames" + 0x94
    let mut cp1252_payload = Vec::new();
    cp1252_payload.extend_from_slice(b"Pages ");
    cp1252_payload.push(0x96);
    cp1252_payload.extend_from_slice(b" ");
    cp1252_payload.push(0x93);
    cp1252_payload.extend_from_slice(b"frames");
    cp1252_payload.push(0x94);
    let slide_cp1252 = ppt_record(0x0000, 0x0FA8, &cp1252_payload);

    let mut slide_payload = Vec::new();
    slide_payload.extend_from_slice(&slide_utf16);
    slide_payload.extend_from_slice(&slide_cp1252);
    let slide_container = ppt_record(0x000F, 0x03EE, &slide_payload);

    let mut stream_data = Vec::new();
    stream_data.extend_from_slice(&master_container);
    stream_data.extend_from_slice(&slide_container);

    let cursor = Cursor::new(Vec::new());
    let mut comp = cfb::CompoundFile::create(cursor).expect("create cfb");
    let mut stream = comp.create_stream("/PowerPoint Document").expect("create ppt stream");
    stream.write_all(&stream_data).expect("write ppt stream");
    drop(stream);

    comp.into_inner().into_inner()
}

#[laravel::test]
async fn users_can_upload_docx_pptx_and_ppt_files_and_reject_unsupported_extensions(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let workflows = workflow::fake();
    let user = User::factory().create().await?;

    let cases = [
        ("DOCX Deck", "lecture.docx", build_sample_docx(), SourceKind::Docx),
        ("PPTX Deck", "slides.pptx", build_sample_pptx(), SourceKind::Pptx),
        ("PPT Deck", "legacy.ppt", build_sample_ppt(), SourceKind::Ppt),
    ];

    for (title, filename, bytes, expected_kind) in cases {
        app.post("/decks")
            .acting_as(&user)
            .form([("title", title), ("model_name", "llama3.2")])
            .attach("source_file", Attachment::from_data(bytes, filename))
            .await
            .assert_redirect();

        let deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq(title))
            .await?
            .expect("uploaded deck created");
        workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == deck.id);

        let source = Source::query()
            .filter(Source::deck_id.eq(deck.id))
            .first_or_fail()
            .await?;
        assert_eq!(source.kind, expected_kind);
        assert_eq!(source.original_filename.as_deref(), Some(filename));
        let stored_path = source.storage_path.expect("stored file path");
        disk.assert_exists(&stored_path).await;
    }

    app.post("/decks")
        .acting_as(&user)
        .from("/decks/create")
        .form([("title", "Spreadsheet Deck"), ("model_name", "llama3.2")])
        .attach(
            "source_file",
            Attachment::from_data(b"not supported".to_vec(), "grades.xlsx"),
        )
        .await
        .assert_invalid(&["source_file"]);

    Ok(())
}

#[laravel::test]
async fn docx_extraction_parses_paragraphs_tables_footnotes_and_runs_workflow(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let parser = DocumentParserService::new();
    let docx_bytes = build_sample_docx();

    let extracted = parser
        .extract_text_from_bytes(SourceKind::Docx, &docx_bytes)
        .expect("docx text extracted");

    assert!(extracted.contains("Operating Systems & Memory — Overview"));
    assert!(!extracted.contains("Deleted Draft Text"));
    assert!(extracted.contains("Mechanism | Purpose"));
    assert!(extracted.contains("Paging | Avoids external fragmentation"));
    assert!(extracted.contains("Notes:"));
    assert!(extracted.contains("TLB caches recent virtual-to-physical translations."));
    assert!(!extracted.contains("Separator should be ignored"));

    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).pending().create().await?;
    let stored_path = "sources/sample.docx";
    disk.put(stored_path, &docx_bytes).await?;

    create!(Source {
        deck: &deck,
        kind: SourceKind::Docx,
        original_filename: Some("sample.docx".to_owned()),
        storage_path: Some(stored_path.to_owned()),
    })
    .await?;

    let llm_json = json!({
        "flashcards": [
            {
                "front": "What does paging avoid?",
                "back": "External fragmentation.",
                "hint": null,
                "explanation": null
            }
        ],
        "quiz_questions": [
            {
                "question": "What does the TLB cache?",
                "options": [
                    "Recent virtual-to-physical translations",
                    "Disk sectors",
                    "CPU registers",
                    "Network packets"
                ],
                "correct_index": 0,
                "rationale": "The Translation Lookaside Buffer caches recent page translations."
            }
        ]
    });

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            json!({ "message": { "content": llm_json.to_string() } }),
        )
        .prevent_stray_requests();
    let _broadcasts = broadcast::fake();

    let run = app.workflow(GenerateStudyDeck::new(deck.id, user.id)).await;
    run.assert_completed();

    http.assert_sent(|req| {
        let data = req.data();
        let prompt = data["messages"][1]["content"].as_str().unwrap_or("");
        prompt.contains("Paging | Avoids external fragmentation")
            && prompt.contains("TLB caches recent virtual-to-physical translations.")
    });

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Ready);
    assert_eq!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(deck.id))
            .count()
            .await?,
        1
    );
    assert_eq!(
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(deck.id))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn pptx_extraction_preserves_slide_order_tables_notes_and_runs_workflow(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let parser = DocumentParserService::new();
    let pptx_bytes = build_sample_pptx();

    let extracted = parser
        .extract_text_from_bytes(SourceKind::Pptx, &pptx_bytes)
        .expect("pptx text extracted");

    let slide1_pos = extracted
        .find("Slide 1:\nFirst Ordered Slide: TCP Handshake")
        .expect("Slide 1 uses presentation.xml order (slide2.xml)");
    let slide2_pos = extracted
        .find("Slide 2:\nSecond Ordered Slide: UDP Basics")
        .expect("Slide 2 uses presentation.xml order (slide1.xml)");
    let slide3_pos = extracted
        .find("Slide 3:\nThird Ordered Slide: QUIC Overview")
        .expect("Slide 3 uses presentation.xml order (slide10.xml)");

    assert!(slide1_pos < slide2_pos && slide2_pos < slide3_pos);
    assert!(extracted.contains("Step | Flag\n1 | SYN"));
    assert!(extracted.contains("Speaker Notes:\nExplain why SYN-ACK acknowledges the client ISN."));
    assert!(!extracted.contains("99"));

    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).pending().create().await?;
    let stored_path = "sources/slides.pptx";
    disk.put(stored_path, &pptx_bytes).await?;

    create!(Source {
        deck: &deck,
        kind: SourceKind::Pptx,
        original_filename: Some("slides.pptx".to_owned()),
        storage_path: Some(stored_path.to_owned()),
    })
    .await?;

    let llm_json = json!({
        "flashcards": [
            {
                "front": "What is Step 1 in TCP handshake?",
                "back": "SYN",
                "hint": null,
                "explanation": null
            }
        ],
        "quiz_questions": [
            {
                "question": "Which flag starts the TCP three-way handshake?",
                "options": ["SYN", "FIN", "RST", "PSH"],
                "correct_index": 0,
                "rationale": "The client sends a SYN segment first."
            }
        ]
    });

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            json!({ "message": { "content": llm_json.to_string() } }),
        )
        .prevent_stray_requests();
    let _broadcasts = broadcast::fake();

    let run = app.workflow(GenerateStudyDeck::new(deck.id, user.id)).await;
    run.assert_completed();

    http.assert_sent(|req| {
        let data = req.data();
        let prompt = data["messages"][1]["content"].as_str().unwrap_or("");
        prompt.contains("Speaker Notes:\nExplain why SYN-ACK acknowledges the client ISN.")
    });

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Ready);

    Ok(())
}

#[laravel::test]
async fn legacy_ppt_extraction_reads_ole2_records_excludes_master_and_falls_back_to_zip(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let parser = DocumentParserService::new();
    let ppt_bytes = build_sample_ppt();

    let extracted = parser
        .extract_text_from_bytes(SourceKind::Ppt, &ppt_bytes)
        .expect("ppt text extracted");

    assert!(extracted.contains("Legacy Slide: Virtual Memory"));
    assert!(extracted.contains("Pages – “frames”"));
    assert!(!extracted.contains("Click to edit Master title style"));

    // Renamed .pptx saved with .ppt extension falls back cleanly via PK zip magic
    let renamed_pptx = build_sample_pptx();
    let fallback_extracted = parser
        .extract_text_from_bytes(SourceKind::Ppt, &renamed_pptx)
        .expect("renamed pptx fallback extracted");
    assert!(fallback_extracted.contains("First Ordered Slide: TCP Handshake"));

    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).pending().create().await?;
    let stored_path = "sources/legacy.ppt";
    disk.put(stored_path, &ppt_bytes).await?;

    create!(Source {
        deck: &deck,
        kind: SourceKind::Ppt,
        original_filename: Some("legacy.ppt".to_owned()),
        storage_path: Some(stored_path.to_owned()),
    })
    .await?;

    let llm_json = json!({
        "flashcards": [
            {
                "front": "What does paging map?",
                "back": "Pages to frames.",
                "hint": null,
                "explanation": null
            }
        ],
        "quiz_questions": [
            {
                "question": "Virtual memory pages map to which physical units?",
                "options": ["Frames", "Segments", "Sectors", "Clusters"],
                "correct_index": 0,
                "rationale": "Physical memory is divided into fixed-size frames."
            }
        ]
    });

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            json!({ "message": { "content": llm_json.to_string() } }),
        )
        .prevent_stray_requests();
    let _broadcasts = broadcast::fake();

    let run = app.workflow(GenerateStudyDeck::new(deck.id, user.id)).await;
    run.assert_completed();

    http.assert_sent(|req| {
        let data = req.data();
        let prompt = data["messages"][1]["content"].as_str().unwrap_or("");
        prompt.contains("Legacy Slide: Virtual Memory")
    });

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Ready);

    Ok(())
}

#[laravel::test]
async fn corrupt_office_documents_fail_extraction_and_mark_deck_failed(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let parser = DocumentParserService::new();

    assert!(matches!(
        parser.extract_text_from_bytes(SourceKind::Docx, b"not a docx zip"),
        Err(DocumentParseError::InvalidDocxArchive(_))
    ));
    assert!(matches!(
        parser.extract_text_from_bytes(SourceKind::Pptx, b"not a pptx zip"),
        Err(DocumentParseError::InvalidPptxArchive(_))
    ));
    assert!(matches!(
        parser.extract_text_from_bytes(SourceKind::Ppt, b"not an ole2 ppt"),
        Err(DocumentParseError::InvalidPptSignature)
    ));

    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).pending().create().await?;
    let stored_path = "sources/corrupt.docx";
    disk.put(stored_path, b"corrupted bytes").await?;

    create!(Source {
        deck: &deck,
        kind: SourceKind::Docx,
        original_filename: Some("corrupt.docx".to_owned()),
        storage_path: Some(stored_path.to_owned()),
    })
    .await?;

    let _broadcasts = broadcast::fake();

    let run = app.workflow(GenerateStudyDeck::new(deck.id, user.id)).await;
    run.assert_failed();

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Failed);
    assert!(refreshed.error_message.is_some());

    Ok(())
}

#[test]
fn chunk_normalized_text_handles_multibyte_utf8_and_overlap() {
    let parser = DocumentParserService::new();
    let sentence = "Résumé — paging maps pages → frames cleanly. ";
    let repeated = sentence.repeat(30);

    let chunks = parser.chunk_normalized_text(&repeated, 450, 100);
    assert!(chunks.len() >= 2);
    for (idx, chunk) in chunks.iter().enumerate() {
        assert_eq!(chunk.index, idx);
        assert_eq!(chunk.char_count, chunk.content.chars().count());
        assert!(chunk.char_count <= 450);
    }
}

#[test]
fn page_section_headers_are_preserved_while_page_number_boilerplate_is_stripped() {
    let parser = DocumentParserService::new();
    let raw = concat!(
        "Page 1:\n",
        "Digital Systems Overview\n",
        "Page 1 of 10\n\n",
        "Page 2:\n",
        "FPGA Architecture\n",
        "Page 2\n"
    );

    let normalized = parser
        .extract_text_from_bytes(SourceKind::Txt, raw.as_bytes())
        .expect("normalized text");

    assert!(normalized.contains("Page 1:\nDigital Systems Overview"));
    assert!(normalized.contains("Page 2:\nFPGA Architecture"));
    assert!(!normalized.contains("Page 1 of 10"));
    assert!(!normalized.ends_with("Page 2"));
}

#[test]
fn fill_in_the_blank_underscores_are_preserved_while_standalone_dividers_and_dot_leaders_are_stripped() {
    let parser = DocumentParserService::new();
    let raw = concat!(
        "Chapter 1 ............. 12\n",
        "________\n",
        "Software tools are collectively called ________.\n",
        "In a digital system, data processing is called the ____________."
    );

    let normalized = parser
        .extract_text_from_bytes(SourceKind::Txt, raw.as_bytes())
        .expect("normalized text");

    assert!(normalized.contains("Chapter 1 12"));
    assert!(!normalized.contains("\n________\n"));
    assert!(normalized.contains("collectively called ________."));
    assert!(normalized.contains("called the ________."));
}
