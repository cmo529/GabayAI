use app::models::{
    AiProvider, AiSetting, Deck, DeckStatus, Flashcard, GLOBAL_AI_SETTING_SCOPE, GenerationMode, QuizQuestion,
    QuizQuestionType, Source, SourceKind, User,
};
use app::services::DocumentParserService;
use app::services::ai::{
    GeneratedChunkMaterial, GeneratedFlashcard, GeneratedQuizQuestion, QuizSignatureInput,
    is_near_duplicate_quiz_question, validate_and_normalize,
};
use app::services::document_parser::{
    GEMINI_CHUNK_CHARS, GEMINI_LECTURE_CHUNK_CHARS, GEMINI_MAX_SECTIONS_PER_CHUNK, LECTURE_OVERLAP_CHARS,
    OLLAMA_LECTURE_CHUNK_CHARS, OLLAMA_MAX_SECTIONS_PER_CHUNK,
};
use app::services::google_ai_studio::{GeminiTask, GoogleAiStudioService};
use app::services::ollama::OllamaService;
use app::services::study_analyzer::{
    AnalyticalFocus, SourceProfile, analyze_chunk_standalone, analyze_document_chunks, classify_text_profile,
};
use app::workflows::GenerateStudyDeck;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{broadcast, storage};

fn rich_lecture_text() -> String {
    concat!(
        "# Virtual Memory & Address Translation\n\n",
        "Translation Lookaside Buffer (TLB): A high-speed associative hardware cache that stores recent virtual-to-physical page translations to avoid slow page table walks.\n",
        "Page Fault: An exception raised when a process accesses a virtual page not currently mapped to a physical frame in RAM.\n",
        "Thrashing: A severe performance bottleneck where the operating system spends more time swapping pages between disk and memory than executing instructions.\n\n",
        "Mechanism | Primary Role\n",
        "Demand Paging | Loads pages only when accessed\n",
        "Working Set Model | Tracks active pages to prevent thrashing\n",
        "Clock Replacement | Approximates LRU using reference bits\n\n",
        "Unlike contiguous memory allocation, paging eliminates external fragmentation while introducing minimal internal fragmentation. ",
        "When a TLB miss occurs, the memory management unit must traverse the multi-level page table, which causes higher memory latency if locality is poor. ",
        "If too many processes compete for limited physical frames, increasing the degree of multiprogramming leads to thrashing and severe throughput collapse."
    )
    .to_owned()
}

#[test]
fn classifies_lecture_documents_quiz_banks_and_mixed_sources_accurately() {
    let numbered_lecture = concat!(
        "Virtual Memory Paging Steps\n",
        "1. Split the virtual address into a page number and an offset.\n",
        "2. Check the Translation Lookaside Buffer for a cached frame mapping.\n",
        "3. On a miss, consult the page table and raise a page fault if the valid bit is 0.\n",
        "4. Load the missing page from backing store into a free frame and restart the instruction.\n"
    );
    assert_eq!(classify_text_profile(numbered_lecture), SourceProfile::LectureDocument);

    let quiz_bank = concat!(
        "1. Which hardware cache accelerates virtual-to-physical address translation?\n",
        "A. Translation Lookaside Buffer\n",
        "B. Arithmetic Logic Unit\n",
        "C. Interrupt Descriptor Table\n",
        "D. Direct Memory Access Controller\n",
        "Answer: A\n\n",
        "2. What happens when a process accesses a valid page not resident in RAM?\n",
        "A. Kernel panic\n",
        "B. Page fault\n",
        "C. Cache eviction\n",
        "D. Context switch failure\n",
        "Answer: B\n"
    );
    assert_eq!(classify_text_profile(quiz_bank), SourceProfile::QuizBank);

    let mixed_source = format!("{}\n\n{}", rich_lecture_text(), quiz_bank);
    assert_eq!(classify_text_profile(&mixed_source), SourceProfile::Mixed);
}

#[test]
fn analyzes_document_outline_active_sections_keywords_and_focuses() {
    let full_text = format!(
        "{}\n\nSlide 2: Page Replacement Policies\n\n{}",
        rich_lecture_text(),
        concat!(
            "Belady's Anomaly: A phenomenon where increasing allocated page frames can increase page faults under FIFO replacement.\n",
            "Least Recently Used (LRU): Evicts the page that has not been referenced for the longest time, avoiding Belady's Anomaly.\n",
            "Compared to FIFO, LRU provides lower fault rates at the cost of extra hardware tracking."
        )
    );

    let parser = DocumentParserService::new();
    let chunks = parser.chunk_normalized_text(&full_text, 1_250, 100);
    assert!(chunks.len() >= 2);

    let contexts = analyze_document_chunks(Some("OS Memory Lecture"), &full_text, &chunks);
    assert_eq!(contexts.len(), chunks.len());
    assert_eq!(contexts[0].document_profile, SourceProfile::LectureDocument);
    assert!(
        contexts[0]
            .document_outline
            .iter()
            .any(|h| h.contains("Virtual Memory & Address Translation"))
    );
    assert!(
        contexts[0]
            .document_outline
            .iter()
            .any(|h| h.contains("Page Replacement Policies"))
    );
    assert!(
        contexts[0]
            .priority_keywords
            .iter()
            .any(|k| k.contains("Translation Lookaside Buffer (TLB)"))
    );
    assert!(contexts[0].priority_keywords.iter().any(|k| k == "Page Fault"));
    assert!(contexts[0].priority_keywords.iter().any(|k| k == "Thrashing"));
    assert!(!contexts[0].priority_keywords.iter().any(|k| k == "TLB"));
    assert!(
        contexts[0]
            .analytical_focuses
            .contains(&AnalyticalFocus::ComparisonsAndTradeoffs)
    );
    assert!(
        contexts[0]
            .analytical_focuses
            .contains(&AnalyticalFocus::CauseEffectAndFailures)
    );

    let last_ctx = contexts.last().expect("last context");
    assert_eq!(
        last_ctx.active_section.as_deref(),
        Some("Slide 2: Page Replacement Policies")
    );
    assert!(
        last_ctx
            .priority_keywords
            .iter()
            .any(|k| k.contains("Least Recently Used (LRU)"))
    );
}

#[test]
fn chunker_prefers_splitting_before_slide_or_heading_boundaries() {
    let parser = DocumentParserService::new();
    let slide1 = format!(
        "Slide 1: Process States\n{}",
        "Processes transition between ready, running, and blocked queues under scheduler control. ".repeat(6)
    );
    let slide2 = format!(
        "Slide 2: CPU Scheduling\n{}",
        "Preemptive schedulers interrupt CPU-bound threads when higher-priority I/O tasks wake up. ".repeat(6)
    );
    let combined = format!("{slide1}\n\n{slide2}");

    let chunks = parser.chunk_normalized_text(&combined, 650, 0);
    assert_eq!(chunks.len(), 2);
    assert!(chunks[0].content.starts_with("Slide 1: Process States"));
    assert!(chunks[1].content.starts_with("Slide 2: CPU Scheduling"));
}

#[laravel::test]
async fn prompts_adapt_between_lecture_documents_and_quiz_banks(_app: Application) -> laravel::Result<()> {
    let lecture = rich_lecture_text();
    let quiz_bank = concat!(
        "1. Which protocol provides reliable ordered delivery?\n",
        "A. TCP\nB. UDP\nC. ICMP\nD. ARP\nAnswer: A\n\n",
        "2. Which protocol translates domain names to IP addresses?\n",
        "A. ARP\nB. DNS\nC. DHCP\nD. BGP\nAnswer: B\n"
    );

    let lecture_payload = json!({
        "flashcards": [
            { "front": "How does a TLB reduce memory access latency?", "back": "It caches recent virtual-to-physical translations." }
        ],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "A database server exhibits high disk activity and collapsing CPU utilization after raising concurrency. Which issue is occurring?",
                "options": ["Thrashing", "External fragmentation", "TLB hit burst", "Clock overflow"],
                "correct_indices": [0],
                "rationale": "Excessive multiprogramming starves each process of its working set, causing thrashing."
            },
            {
                "question_type": "single_choice",
                "question": "When a workload loses spatial locality, why does average memory access time spike?",
                "options": [
                    "Frequent TLB misses trigger multi-level page table walks",
                    "Internal fragmentation doubles frame sizes",
                    "Demand paging disables the MMU",
                    "Contiguous allocation compacts RAM"
                ],
                "correct_indices": [0],
                "rationale": "TLB misses force slower page-table lookups in main memory."
            },
            {
                "question_type": "true_false",
                "question": "Paging eliminates external fragmentation by mapping virtual pages to fixed-size physical frames.",
                "options": ["True", "False"],
                "correct_indices": [0],
                "rationale": "Any free physical frame can back any virtual page."
            }
        ]
    });

    let quiz_payload = json!({
        "flashcards": [
            { "front": "What does TCP guarantee?", "back": "Reliable, ordered byte-stream delivery." }
        ],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "Which protocol provides reliable ordered delivery?",
                "options": ["TCP", "UDP", "ICMP", "ARP"],
                "correct_indices": [0],
                "rationale": "TCP uses sequence numbers and acknowledgments."
            }
        ]
    });

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::sequence()
                .push(json!({ "message": { "content": lecture_payload.to_string() } }))
                .push(json!({ "message": { "content": quiz_payload.to_string() } })),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    ollama
        .generate_study_material(
            "http://localhost:11434",
            "llama3.2",
            &lecture,
            0,
            1,
            GenerationMode::Both,
        )
        .await?;
    ollama
        .generate_study_material(
            "http://localhost:11434",
            "llama3.2",
            quiz_bank,
            0,
            1,
            GenerationMode::Both,
        )
        .await?;

    let requests = http.recorded();
    assert_eq!(requests.len(), 2);

    let req0 = requests[0].0.data();
    let lecture_sys = req0["messages"][0]["content"].as_str().unwrap_or("");
    let lecture_user = req0["messages"][1]["content"].as_str().unwrap_or("");
    assert!(lecture_sys.contains("situational/scenario"));
    assert!(lecture_user.contains("Document Analysis:"));
    assert!(lecture_user.contains("Priority Keywords:"));
    assert!(lecture_user.contains("Active Section: Virtual Memory & Address Translation"));
    assert_eq!(req0["options"]["temperature"], json!(0.3));

    let req1 = requests[1].0.data();
    let quiz_sys = req1["messages"][0]["content"].as_str().unwrap_or("");
    let quiz_user = req1["messages"][1]["content"].as_str().unwrap_or("");
    assert!(quiz_sys.contains("Extract EVERY complete explicit question"));
    assert!(quiz_user.contains("Explicit Quiz / Exam Bank"));
    assert_eq!(req1["options"]["temperature"], json!(0.15));

    Ok(())
}

#[test]
fn validate_and_normalize_sanitizes_prefixes_and_rejects_broken_questions() {
    let raw = GeneratedChunkMaterial {
        flashcards: vec![
            GeneratedFlashcard {
                front: "1. What is 802.11?".to_owned(),
                back: "The IEEE wireless LAN standard.".to_owned(),
                hint: None,
                explanation: None,
            },
            GeneratedFlashcard {
                front: "Q2) What is QoS?".to_owned(),
                back: "Quality of Service traffic prioritization.".to_owned(),
                hint: None,
                explanation: None,
            },
        ],
        quiz_questions: vec![
            GeneratedQuizQuestion {
                question_type: QuizQuestionType::SingleChoice,
                question: "1. Which standard governs 802.11 wireless networks?".to_owned(),
                options: vec![
                    "A. IEEE 802.11 Wi-Fi".to_owned(),
                    "b) IEEE 802.3 Ethernet".to_owned(),
                    "(C) IEEE 802.15 Bluetooth".to_owned(),
                    "D: IEEE 802.1Q VLAN".to_owned(),
                ],
                correct_index: 0,
                correct_indices: vec![0],
                matching_pairs: vec![],
                accepted_answers: vec![],
                rationale: "802.11 defines Wi-Fi MAC and PHY layers.".to_owned(),
            },
            // Bare letter options should still work untouched
            GeneratedQuizQuestion {
                question_type: QuizQuestionType::SingleChoice,
                question: "Which choice is right?".to_owned(),
                options: vec!["A".to_owned(), "B".to_owned(), "C".to_owned(), "D".to_owned()],
                correct_index: 1,
                correct_indices: vec![1],
                matching_pairs: vec![],
                accepted_answers: vec![],
                rationale: "B is correct.".to_owned(),
            },
            // Rejected: shuffle-unsafe option
            GeneratedQuizQuestion {
                question_type: QuizQuestionType::SingleChoice,
                question: "Which factors affect latency?".to_owned(),
                options: vec![
                    "Propagation".to_owned(),
                    "Queuing".to_owned(),
                    "Serialization".to_owned(),
                    "All of the above".to_owned(),
                ],
                correct_index: 3,
                correct_indices: vec![3],
                matching_pairs: vec![],
                accepted_answers: vec![],
                rationale: "Should be rejected.".to_owned(),
            },
            // Rejected: duplicate options
            GeneratedQuizQuestion {
                question_type: QuizQuestionType::SingleChoice,
                question: "Which protocol is connectionless?".to_owned(),
                options: vec!["UDP".to_owned(), "udp".to_owned(), "TCP".to_owned(), "SCTP".to_owned()],
                correct_index: 0,
                correct_indices: vec![0],
                matching_pairs: vec![],
                accepted_answers: vec![],
                rationale: "Should be rejected.".to_owned(),
            },
            // Rejected: all options marked correct in multiple_select
            GeneratedQuizQuestion {
                question_type: QuizQuestionType::MultipleSelect,
                question: "Which apply to TCP?".to_owned(),
                options: vec![
                    "Ordered".to_owned(),
                    "Reliable".to_owned(),
                    "Flow-controlled".to_owned(),
                ],
                correct_index: 0,
                correct_indices: vec![0, 1, 2],
                matching_pairs: vec![],
                accepted_answers: vec![],
                rationale: "Should be rejected.".to_owned(),
            },
            // Rejected: chunk leak phrase
            GeneratedQuizQuestion {
                question_type: QuizQuestionType::TrueFalse,
                question: "In this chunk, thrashing improves throughput.".to_owned(),
                options: vec!["True".to_owned(), "False".to_owned()],
                correct_index: 1,
                correct_indices: vec![1],
                matching_pairs: vec![],
                accepted_answers: vec![],
                rationale: "Should be rejected.".to_owned(),
            },
        ],
    };

    let valid = validate_and_normalize(raw, GenerationMode::Both).expect("valid items kept");
    assert_eq!(valid.flashcards.len(), 2);
    assert_eq!(valid.flashcards[0].front, "What is 802.11?");
    assert_eq!(valid.flashcards[1].front, "What is QoS?");

    assert_eq!(valid.quiz_questions.len(), 2);
    assert_eq!(
        valid.quiz_questions[0].question,
        "Which standard governs 802.11 wireless networks?"
    );
    assert_eq!(
        valid.quiz_questions[0].options,
        vec![
            "IEEE 802.11 Wi-Fi",
            "IEEE 802.3 Ethernet",
            "IEEE 802.15 Bluetooth",
            "IEEE 802.1Q VLAN"
        ]
    );
    assert_eq!(valid.quiz_questions[1].options, vec!["A", "B", "C", "D"]);
}

#[laravel::test]
async fn quality_refinement_retry_upgrades_shallow_lecture_quiz_and_falls_back_safely(
    _app: Application,
) -> laravel::Result<()> {
    let lecture = rich_lecture_text();
    let context = analyze_chunk_standalone(&lecture);

    let shallow_draft = json!({
        "flashcards": [
            { "front": "What is a TLB?", "back": "A hardware translation cache." }
        ],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "What is a TLB?",
                "options": ["Translation cache", "Disk block", "Scheduler", "Interrupt"],
                "correct_indices": [0],
                "rationale": "TLB caches translations."
            },
            {
                "question_type": "single_choice",
                "question": "What is a page fault?",
                "options": ["Missing page exception", "CPU stall", "Bus lock", "Deadlock"],
                "correct_indices": [0],
                "rationale": "Raised when a page is not in RAM."
            },
            {
                "question_type": "single_choice",
                "question": "What is thrashing?",
                "options": ["Excessive paging", "Fast caching", "DMA transfer", "Interrupt handling"],
                "correct_indices": [0],
                "rationale": "Too much swapping hurts throughput."
            }
        ]
    });

    let upgraded_draft = json!({
        "flashcards": [
            { "front": "Why does a TLB miss hurt performance?", "back": "It forces a slower page-table walk in main memory." }
        ],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "A server runs 40 memory-heavy workers on limited RAM, causing disk I/O to spike while CPU utilization drops to 5%. What is the root cause?",
                "options": [
                    "Thrashing from exceeding available working-set frames",
                    "Internal fragmentation inside each virtual page",
                    "A high TLB hit rate bypassing the MMU",
                    "Contiguous allocation locking free frames"
                ],
                "correct_indices": [0],
                "rationale": "Processes continually fault on each other's working sets, causing thrashing."
            },
            {
                "question_type": "multiple_select",
                "question": "An engineer observes rising page faults after adding more concurrent jobs. Which two mechanisms mitigate this bottleneck?",
                "options": [
                    "Tracking each process's working set",
                    "Reducing the degree of multiprogramming",
                    "Disabling demand paging altogether",
                    "Increasing external fragmentation"
                ],
                "correct_indices": [0, 1],
                "rationale": "Respecting working sets and capping concurrency keeps active pages resident."
            },
            {
                "question_type": "matching",
                "question": "Match each virtual memory mechanism to its operational effect.",
                "matching_pairs": [
                    { "left": "TLB", "right": "Caches recent page-to-frame translations" },
                    { "left": "Clock Replacement", "right": "Approximates LRU via reference bits" },
                    { "left": "Demand Paging", "right": "Loads pages only upon access" }
                ],
                "rationale": "Each mechanism targets lookup speed, eviction, or loading."
            }
        ]
    });

    // 1. Ollama: shallow attempt 0 triggers quality critique -> attempt 1 returns upgraded situational quiz
    let ollama_http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::sequence()
                .push(json!({ "message": { "content": shallow_draft.to_string() } }))
                .push(json!({ "message": { "content": upgraded_draft.to_string() } }))
                // 2. Fallback test: shallow attempt 0 + malformed attempt 1 -> gracefully returns attempt 0
                .push(json!({ "message": { "content": shallow_draft.to_string() } }))
                .push(json!({ "message": { "content": "{ malformed json on retry" } })),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    let (upgraded, _) = ollama
        .generate_study_material_with_context_and_usage(
            "http://localhost:11434",
            "llama3.2",
            &lecture,
            0,
            1,
            GenerationMode::Both,
            &context,
        )
        .await?;

    assert!(upgraded.quiz_questions[0].question.contains("memory-heavy workers"));
    assert_eq!(
        upgraded.quiz_questions[1].question_type,
        QuizQuestionType::MultipleSelect
    );
    assert_eq!(upgraded.quiz_questions[2].question_type, QuizQuestionType::Matching);

    let (fallback, _) = ollama
        .generate_study_material_with_context_and_usage(
            "http://localhost:11434",
            "llama3.2",
            &lecture,
            0,
            1,
            GenerationMode::Both,
            &context,
        )
        .await?;

    assert_eq!(fallback.quiz_questions.len(), 3);
    assert_eq!(fallback.quiz_questions[0].question, "What is a TLB?");

    let sent = ollama_http.recorded();
    assert_eq!(sent.len(), 4);
    assert!(
        sent[1].0.data()["messages"][2]["content"]
            .as_str()
            .unwrap_or("")
            .contains("Quality critique")
    );
    assert_eq!(sent[1].0.data()["options"]["temperature"], json!(0.2));

    // 3. Google AI Studio: shallow attempt 0 triggers quality critique -> attempt 1 upgrades
    let google_http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            client::sequence()
                .push(json!({
                    "candidates": [{ "content": { "parts": [{ "text": shallow_draft.to_string() }] } }]
                }))
                .push(json!({
                    "candidates": [{ "content": { "parts": [{ "text": upgraded_draft.to_string() }] } }]
                })),
        )
        .prevent_stray_requests();

    let google = GoogleAiStudioService::new();
    let (google_upgraded, _) = google
        .generate_study_material_with_context_and_usage(
            "AIzaQualityTest",
            "gemini-2.5-flash",
            &lecture,
            0,
            1,
            GenerationMode::Both,
            &context,
        )
        .await?;

    assert!(
        google_upgraded.quiz_questions[0]
            .question
            .contains("memory-heavy workers")
    );
    google_http.assert_sent_count(2);

    Ok(())
}

#[laravel::test]
async fn workflow_deduplicates_paraphrased_overlap_questions_while_keeping_distinct_concepts(
    app: Application,
) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).pending().create().await?;

    // Guard check: short distinct concepts must never be treated as near-duplicates.
    let lan_sig = QuizSignatureInput {
        question_type: QuizQuestionType::SingleChoice,
        question: "What is a LAN?",
        options: &[],
        correct_answer_text: "Local Area Network".to_owned(),
    };
    let wan_sig = QuizSignatureInput {
        question_type: QuizQuestionType::SingleChoice,
        question: "What is a WAN?",
        options: &[],
        correct_answer_text: "Wide Area Network".to_owned(),
    };
    assert!(!is_near_duplicate_quiz_question(&lan_sig, &wan_sig));

    let long_lecture = (1..=20)
        .map(|i| {
            format!(
                "Paragraph {i}: Virtual memory paging maps fixed-size virtual pages through the Translation Lookaside Buffer (TLB) to avoid thrashing and external fragmentation."
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    assert!(long_lecture.chars().count() > 2_800);

    let chunk_0 = json!({
        "flashcards": [
            { "front": "What is a LAN?", "back": "Local Area Network." },
            { "front": "What is a WAN?", "back": "Wide Area Network." },
            { "front": "How does a Translation Lookaside Buffer improve paging lookup speed?", "back": "It caches recent virtual-to-physical page translations in fast associative hardware." }
        ],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "A compute node suffers repeated memory stalls during page table lookups because spatial locality collapsed. Which hardware cache normally prevents these full walks?",
                "options": [
                    "Translation Lookaside Buffer",
                    "Interrupt Vector Table",
                    "Disk Write Buffer",
                    "Branch Target Buffer"
                ],
                "correct_indices": [0],
                "rationale": "The TLB caches recent virtual-to-physical translations."
            },
            {
                "question_type": "single_choice",
                "question": "What is a LAN?",
                "options": ["Local Area Network", "Wide Area Network", "Storage Bus", "Packet Switch"],
                "correct_indices": [0],
                "rationale": "LAN stands for Local Area Network."
            }
        ]
    });

    let chunk_1 = json!({
        "flashcards": [
            // Paraphrased overlap of chunk_0 card
            { "front": "How does the Translation Lookaside Buffer improve paging lookup speed in memory?", "back": "Caches recent virtual-to-physical page translations in associative hardware." },
            { "front": "What triggers a page fault?", "back": "Accessing a valid virtual page not currently resident in RAM." }
        ],
        "quiz_questions": [
            // Paraphrased overlap of chunk_0 scenario
            {
                "question_type": "single_choice",
                "question": "When a compute node suffers repeated memory stalls during page table lookups because spatial locality collapsed, which hardware cache prevents full walks?",
                "options": [
                    "Translation Lookaside Buffer",
                    "Interrupt Vector Table",
                    "Disk Write Buffer",
                    "Branch Target Buffer"
                ],
                "correct_indices": [0],
                "rationale": "The TLB caches recent translations."
            },
            // Distinct short question (must be kept!)
            {
                "question_type": "single_choice",
                "question": "What is a WAN?",
                "options": ["Wide Area Network", "Local Area Network", "Virtual Frame", "Cache Line"],
                "correct_indices": [0],
                "rationale": "WAN stands for Wide Area Network."
            }
        ]
    });

    create!(Source {
        deck: &deck,
        kind: SourceKind::Paste,
        raw_text: Some(long_lecture),
    })
    .await?;

    let _http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::sequence()
                .push(json!({ "message": { "content": chunk_0.to_string() } }))
                .push(json!({ "message": { "content": chunk_1.to_string() } })),
        )
        .prevent_stray_requests();

    let run = app.workflow(GenerateStudyDeck::new(deck.id, user.id)).await;
    run.assert_completed();

    let cards = Flashcard::query().filter(Flashcard::deck_id.eq(deck.id)).get().await?;
    let questions = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .get()
        .await?;

    // 3 + 2 - 1 paraphrased card = 4 flashcards
    assert_eq!(cards.len(), 4);
    // 2 + 2 - 1 paraphrased question = 3 questions (LAN + WAN both kept)
    assert_eq!(questions.len(), 3);

    Ok(())
}

#[test]
fn gemini_thinking_budget_elevates_study_material_for_flash_and_pro_while_keeping_lite_zero() {
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-2.5-flash", GeminiTask::StudyMaterial),
        Some(json!({ "thinkingBudget": 512 }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-2.5-pro", GeminiTask::StudyMaterial),
        Some(json!({ "thinkingBudget": 512 }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-2.5-flash-lite", GeminiTask::StudyMaterial),
        Some(json!({ "thinkingBudget": 0 }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-2.5-flash", GeminiTask::Explanation),
        Some(json!({ "thinkingBudget": 0 }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-2.5-pro", GeminiTask::Explanation),
        Some(json!({ "thinkingBudget": 128 }))
    );
}

fn sample_28_slide_fpga_lecture() -> String {
    let slides = [
        "Slide 1:\nDigital Systems, FPGAs, and the Design Flow\nModule 1",
        "Slide 2:\nTopics:\n1. Signals\n2. Field-Programmable Gate Arrays (FPGAs)\n3. FPGA Internal Organization\n4. Electronic Design Automation (EDA)\n5. FPGA Design Flow\n6. FPGA Devices and Platforms\n7. Microprocessor Software vs. VHDL for FPGA",
        "Slide 3:\nLearning Objectives\nAt the end of the lesson, students should be able to:\n● Explain the concept of digital signals.\n● Define and describe an FPGA.\n● Identify the major components inside an FPGA.\n● Explain the EDA and FPGA design flow.",
        "Slide 4:\nWhat is a Signal?\nA signal is a physical quantity used to carry information.\nIn digital systems, signals commonly represent:\n● Binary 0\n● Binary 1\nDigital Signal:\n● Has discrete values.\n● Commonly uses two logic levels.",
        "Slide 5:\nAnalog vs. Digital Signals",
        "Slide 6:\nDigital Logic Levels\nLogic 0\n● Low voltage\n● OFF state\n● False\nLogic 1\n● High voltage\n● ON state\n● True\nDigital circuits use logic gates to process these signals.",
        "Slide 7:\nWhat is an FPGA?\nFPGA = Field-Programmable Gate Array\nAn FPGA is a programmable integrated circuit that allows users to configure digital hardware after manufacturing.\nKey characteristics:\n● Reconfigurable\n● Parallel processing\n● Hardware-based computation",
        "Slide 8:\nWhy Use FPGAs?\nFPGAs are useful because they provide:\n1. Flexibility — hardware can be reconfigured.\n2. Parallelism — multiple operations can occur simultaneously.\n3. Performance — hardware executes operations efficiently.\n4. Rapid Prototyping — designs can be tested before producing an ASIC.",
        "Slide 9:\nFPGA vs. Microprocessor",
        "Slide 10:\nFPGA Internal Organization\nMajor FPGA components include:\n1. Configurable Logic Blocks (CLBs)\n2. Look-Up Tables (LUTs)\n3. Flip-Flops\n4. Programmable Interconnects\n5. Input/Output Blocks (I/O)\n6. Block RAM\n7. DSP Blocks\n8. Clock Management Resources",
        "Slide 11:\nConfigurable Logic Blocks\nConfigurable Logic Blocks (CLBs) provide programmable logic.\nThey commonly contain:\n● Look-Up Tables\n● Flip-flops\n● Multiplexers\n● Carry logic",
        "Slide 12:\nLook-Up Tables and Flip-Flops\nLook-Up Table (LUT)\n● Implements combinational logic.\n● Stores predefined output values.\nFlip-Flop\n● Stores one bit.\n● Used for sequential logic.\n● Usually controlled by a clock.",
        "Slide 13:\nFPGA Interconnect and I/O\nProgrammable Interconnect\nConnects FPGA resources together.\nI/O Blocks\nProvide connections between:\n● Internal FPGA logic\n● External pins\n● Sensors\n● Displays",
        "Slide 14:\nElectronic Design Automation\nElectronic Design Automation (EDA) refers to software tools used to design, simulate, analyze, and implement electronic systems.",
        "Slide 15:\nFPGA Design Flow",
        "Slide 16:\nDesign Entry\nDesigners can describe an FPGA system using:\n1. VHDL\n2. Verilog\n3. SystemVerilog\n4. Block diagrams\n5. IP cores",
        "Slide 17:\nSimulation and Verification\nSimulation\n● Tests the design virtually.\n● Detects logical errors.\n● Uses testbenches.\n● Does not require physical hardware.",
        "Slide 18:\nSynthesis\nSynthesis converts HDL into a hardware representation.\nSynthesis determines:\n1. Logic elements required\n2. Connections\n3. Registers\n4. Hardware resources",
        "Slide 19:\nImplementation and Bitstream\nImplementation\nPlaces and connects the synthesized logic into the FPGA.\nIncludes:\n● Placement\n● Routing\n● Timing analysis\nBitstream\nThe final configuration data used to program the FPGA.",
        "Slide 20:\nFPGA Devices\nFPGA devices vary according to:\n● Logic capacity\n● Number of I/O pins\n● Memory resources\n● DSP resources\n● Speed",
        "Slide 21:\nFPGA Development Platforms\nExamples:\n● Xilinx/AMD development boards\n● Intel FPGA development boards\n● Lattice FPGA boards\n● Digilent FPGA boards",
        "Slide 22:\nFPGA Applications",
        "Slide 23:\nMicroprocessor Software\nA microprocessor executes instructions written in programming languages such as:\n● C\n● C++\n● Python\n● Assembly",
        "Slide 24:\nVHDL for FPGA\nVHDL = VHSIC Hardware Description Language\nVHDL describes the behavior and structure of digital hardware.\nentity AND_GATE is\nPort ( A : in STD_LOGIC; B : in STD_LOGIC; Y : out STD_LOGIC );",
        "Slide 25:\nSoftware vs. Hardware Description\nSoftware Programming | FPGA/VHDL Design\nDescribes instructions | Describes hardware\nRuns on processor | Synthesized into FPGA logic\nMainly sequential execution | Naturally supports parallel operations\nCompiler produces machine code | Synthesis produces hardware",
        "Slide 26:\nParallelism in FPGA Design\nFPGA advantage:\n● Multiple hardware operations can execute simultaneously.\n● Suitable for real-time and high-throughput applications.",
        "Slide 27:\nKey Takeaways\n● A signal carries information in a digital system.\n● An FPGA is a programmable digital hardware device.\n● EDA tools support the FPGA development process.",
        "Slide 28:\nEnd of Slide",
    ];
    slides.join("\n\n")
}

#[test]
fn slide_deck_chunking_and_coverage_targets_scale_to_thirty_plus_questions_for_28_slide_lecture() {
    let parser = DocumentParserService::new();
    let lecture = sample_28_slide_fpga_lecture();

    let gemini_chunks = parser.chunk_document_text(
        &lecture,
        GEMINI_LECTURE_CHUNK_CHARS,
        LECTURE_OVERLAP_CHARS,
        Some(GEMINI_MAX_SECTIONS_PER_CHUNK),
    );
    let ollama_chunks = parser.chunk_document_text(
        &lecture,
        OLLAMA_LECTURE_CHUNK_CHARS,
        LECTURE_OVERLAP_CHARS,
        Some(OLLAMA_MAX_SECTIONS_PER_CHUNK),
    );

    assert_eq!(gemini_chunks.len(), 4);
    assert_eq!(gemini_chunks[0].page_range, Some((1, 7)));
    assert_eq!(gemini_chunks[3].page_range, Some((22, 28)));
    assert_eq!(ollama_chunks.len(), 6);

    let contexts = analyze_document_chunks(Some("Malbog - HDL"), &lecture, &gemini_chunks);
    let all_keywords: Vec<String> = contexts
        .iter()
        .flat_map(|ctx| ctx.priority_keywords.iter().cloned())
        .collect();

    assert!(all_keywords.iter().any(|k| k == "FPGA" || k.contains("FPGA")));
    assert!(all_keywords.iter().any(|k| k == "VHDL" || k.contains("VHDL")));
    assert!(contexts.iter().any(|ctx| {
        ctx.key_relationships
            .iter()
            .any(|r| r.contains("Field-Programmable Gate Array"))
    }));

    let quiz_only_min_sum: usize = gemini_chunks
        .iter()
        .zip(&contexts)
        .map(|(chunk, ctx)| {
            ctx.coverage_targets(&chunk.content, GenerationMode::QuizOnly, Some(7))
                .min_quiz
        })
        .sum();
    let quiz_only_max_sum: usize = gemini_chunks
        .iter()
        .zip(&contexts)
        .map(|(chunk, ctx)| {
            ctx.coverage_targets(&chunk.content, GenerationMode::QuizOnly, Some(7))
                .max_quiz
        })
        .sum();
    let both_cards_min_sum: usize = gemini_chunks
        .iter()
        .zip(&contexts)
        .map(|(chunk, ctx)| {
            ctx.coverage_targets(&chunk.content, GenerationMode::Both, Some(7))
                .min_flashcards
        })
        .sum();
    let both_quiz_min_sum: usize = gemini_chunks
        .iter()
        .zip(&contexts)
        .map(|(chunk, ctx)| {
            ctx.coverage_targets(&chunk.content, GenerationMode::Both, Some(7))
                .min_quiz
        })
        .sum();

    assert!(
        quiz_only_min_sum >= 32,
        "expected >=32 min quiz, got {quiz_only_min_sum}"
    );
    assert!(
        quiz_only_max_sum >= 48,
        "expected >=48 max quiz, got {quiz_only_max_sum}"
    );
    assert!(
        both_cards_min_sum >= 30,
        "expected >=30 min cards, got {both_cards_min_sum}"
    );
    assert!(
        both_quiz_min_sum >= 28,
        "expected >=28 min quiz in Both, got {both_quiz_min_sum}"
    );
}

#[laravel::test]
async fn coverage_gap_triggers_additive_supplemental_pass_and_merges_without_duplicates_for_both_providers(
    _app: Application,
) -> laravel::Result<()> {
    let parser = DocumentParserService::new();
    let lecture = sample_28_slide_fpga_lecture();
    let chunks = parser.chunk_document_text(
        &lecture,
        GEMINI_LECTURE_CHUNK_CHARS,
        LECTURE_OVERLAP_CHARS,
        Some(GEMINI_MAX_SECTIONS_PER_CHUNK),
    );
    let contexts = analyze_document_chunks(Some("Malbog - HDL"), &lecture, &chunks);
    let chunk_text = &chunks[1].content;
    let context = &contexts[1];

    let initial_under_covered = json!({
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "An engineer needs combinational truth-table logic and 1-bit clocked storage. Which FPGA resources implement them?",
                "options": ["LUTs and Flip-Flops", "DSP and Block RAM", "I/O and Clock", "ASIC and MCU"],
                "correct_indices": [0],
                "rationale": "LUTs store truth-table outputs while Flip-Flops hold sequential state."
            },
            {
                "question_type": "true_false",
                "question": "An FPGA can be reconfigured in hardware after manufacturing.",
                "options": ["True", "False"],
                "correct_indices": [0],
                "rationale": "Field programmability allows post-fabrication hardware reconfiguration."
            },
            {
                "question_type": "single_choice",
                "question": "A design team wants rapid hardware prototyping before fabricating an ASIC. Which device fits best?",
                "options": ["FPGA", "Microcontroller", "CPU cache", "Mask ROM"],
                "correct_indices": [0],
                "rationale": "FPGAs support rapid hardware prototyping prior to ASIC tape-out."
            }
        ]
    });

    let supplemental_items = json!({
        "quiz_questions": [
            // Duplicate of attempt 0 (should be deduplicated on merge)
            {
                "question_type": "true_false",
                "question": "An FPGA can be reconfigured in hardware after manufacturing.",
                "options": ["True", "False"],
                "correct_indices": [0],
                "rationale": "Field programmability allows post-fabrication hardware reconfiguration."
            },
            {
                "question_type": "multiple_select",
                "question": "Which components are commonly packaged inside a Configurable Logic Block (CLB)? (Select all that apply)",
                "options": ["Look-Up Tables", "Flip-flops", "Multiplexers", "Carry logic", "USB PHY"],
                "correct_indices": [0, 1, 2, 3],
                "rationale": "CLBs contain LUTs, flip-flops, multiplexers, and carry logic."
            },
            {
                "question_type": "single_choice",
                "question": "Which FPGA subsystem connects internal logic blocks to external sensors and displays?",
                "options": ["Input/Output Blocks (I/O)", "DSP Blocks", "Carry Logic", "Clock Dividers"],
                "correct_indices": [0],
                "rationale": "I/O blocks bridge internal FPGA fabric with external pins and peripherals."
            },
            {
                "question_type": "matching",
                "question": "Match each FPGA resource to its dedicated responsibility.",
                "matching_pairs": [
                    { "left": "Programmable Interconnect", "right": "Routes signals between FPGA resources" },
                    { "left": "Block RAM", "right": "Provides on-chip embedded memory storage" },
                    { "left": "DSP Blocks", "right": "Accelerates multiply-accumulate arithmetic" }
                ],
                "rationale": "Interconnects route logic while BRAM and DSPs handle memory and math."
            }
        ]
    });

    // 1. Google AI Studio merges supplemental pass and sums token usage
    let google_http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            client::sequence()
                .push(json!({
                    "candidates": [{ "content": { "parts": [{ "text": initial_under_covered.to_string() }] } }],
                    "usageMetadata": { "promptTokenCount": 400, "candidatesTokenCount": 150 }
                }))
                .push(json!({
                    "candidates": [{ "content": { "parts": [{ "text": supplemental_items.to_string() }] } }],
                    "usageMetadata": { "promptTokenCount": 520, "candidatesTokenCount": 210 }
                })),
        )
        .prevent_stray_requests();

    let google = GoogleAiStudioService::new();
    let (merged, merged_usage) = google
        .generate_study_material_with_context_and_usage(
            "AIzaCoverageKey",
            "gemini-2.5-flash",
            chunk_text,
            1,
            chunks.len(),
            GenerationMode::QuizOnly,
            context,
        )
        .await?;

    google_http.assert_sent_count(2);
    assert_eq!(merged.quiz_questions.len(), 6);
    assert_eq!(merged_usage.prompt_tokens, 920);
    assert_eq!(merged_usage.output_tokens, 360);
    let sent_google = google_http.recorded();
    let sent_google_data = sent_google[1].0.data();
    let followup_prompt = sent_google_data["contents"][1]["parts"][0]["text"]
        .as_str()
        .unwrap_or("");
    assert!(followup_prompt.contains("Already covered quiz questions"));
    assert!(followup_prompt.contains("Uncovered Priority Keywords:"));

    // 2. Ollama merges on success and falls back cleanly to attempt 0 if supplemental pass errors
    let ollama_http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::sequence()
                .push(json!({
                    "message": { "content": initial_under_covered.to_string() },
                    "prompt_eval_count": 300,
                    "eval_count": 120
                }))
                .push(json!({
                    "message": { "content": supplemental_items.to_string() },
                    "prompt_eval_count": 380,
                    "eval_count": 160
                }))
                .push(json!({
                    "message": { "content": initial_under_covered.to_string() },
                    "prompt_eval_count": 300,
                    "eval_count": 120
                }))
                .push(json!({
                    "message": { "content": "{ malformed supplemental json" }
                })),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    let (ollama_merged, ollama_usage) = ollama
        .generate_study_material_with_context_and_usage(
            "http://localhost:11434",
            "llama3.2",
            chunk_text,
            1,
            chunks.len(),
            GenerationMode::QuizOnly,
            context,
        )
        .await?;
    assert_eq!(ollama_merged.quiz_questions.len(), 6);
    assert_eq!(ollama_usage.prompt_tokens, 680);
    assert_eq!(ollama_usage.output_tokens, 280);

    let (ollama_fallback, fallback_usage) = ollama
        .generate_study_material_with_context_and_usage(
            "http://localhost:11434",
            "llama3.2",
            chunk_text,
            1,
            chunks.len(),
            GenerationMode::QuizOnly,
            context,
        )
        .await?;
    assert_eq!(ollama_fallback.quiz_questions.len(), 3);
    assert_eq!(fallback_usage.prompt_tokens, 300);
    ollama_http.assert_sent_count(4);

    Ok(())
}

fn build_synthetic_pdf(page_texts: &[&str]) -> Vec<u8> {
    let page_count = page_texts.len();
    let font_obj_id = 3 + page_count * 2;
    let total_objects = font_obj_id;
    let mut objects: Vec<(usize, String)> = Vec::with_capacity(total_objects);

    objects.push((1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()));

    let kids: Vec<String> = (0..page_count).map(|i| format!("{} 0 R", 3 + i * 2)).collect();
    objects.push((
        2,
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), page_count),
    ));

    for (i, text) in page_texts.iter().enumerate() {
        let page_id = 3 + i * 2;
        let content_id = page_id + 1;
        objects.push((
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 {font_obj_id} 0 R >> >> /Contents {content_id} 0 R >>"
            ),
        ));
        let escaped = text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
        let stream_body = if escaped.is_empty() {
            String::new()
        } else {
            format!("BT /F1 12 Tf 72 720 Td ({escaped}) Tj ET")
        };
        objects.push((
            content_id,
            format!("<< /Length {} >>\nstream\n{stream_body}\nendstream", stream_body.len()),
        ));
    }

    objects.push((
        font_obj_id,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ));

    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(total_objects);
    for (id, body) in &objects {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{id} 0 obj\n{body}\nendobj\n"));
    }

    let xref_offset = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", total_objects + 1));
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        total_objects + 1
    ));
    pdf.into_bytes()
}

#[laravel::test]
async fn visual_pdf_workflow_attaches_pdf_only_for_sparse_page_chunks_and_scopes_prompt_to_page_range(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let _broadcasts = broadcast::fake();
    let user = User::factory().create().await?;

    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaVisualPdfKey".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    // 14-page slide PDF: Pages 1-7 all rich text, Pages 8-14 contain an image-only slide (Page 10)
    let rich = "Digital logic uses configurable LUTs, Flip-Flops, Block RAM, DSP blocks, and programmable interconnects to implement parallel hardware.";
    let pages: Vec<&str> = vec![
        rich,
        rich,
        rich,
        rich,
        rich,
        rich,
        rich,
        rich,
        rich,
        "FPGA Design Flow", // sparse interior slide (<120 chars), e.g., diagram slide
        rich,
        rich,
        rich,
        rich,
    ];
    let pdf_bytes = build_synthetic_pdf(&pages);

    let parser = DocumentParserService::new();
    let extracted = parser.extract_pdf_with_metadata(&pdf_bytes).expect("pdf parsed");
    assert_eq!(extracted.page_count, 14);
    assert!(extracted.is_slide_deck);
    assert_eq!(extracted.sparse_pages, vec![10]);
    assert!(!extracted.is_scanned);

    disk.put("sources/fpga-slides.pdf", &pdf_bytes).await?;

    let deck = create!(Deck {
        user: &user,
        title: "Visual PDF Slides",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        generation_mode: GenerationMode::QuizOnly,
        status: DeckStatus::Pending,
    })
    .await?;
    create!(Source {
        deck: &deck,
        kind: SourceKind::Pdf,
        original_filename: Some("fpga-slides.pdf".to_owned()),
        storage_path: Some("sources/fpga-slides.pdf".to_owned()),
    })
    .await?;

    // Return 8 non-overlapping valid questions per chunk so neither chunk triggers a supplemental call.
    let make_chunk_response = |prefix: &str| {
        let qs: Vec<_> = (1..=8)
            .map(|i| {
                json!({
                    "question_type": "single_choice",
                    "question": format!("{prefix} scenario {i}: An FPGA design requires parallel hardware step {i}. Which component fits?"),
                    "options": [
                        format!("{prefix} Component A{i}"),
                        format!("{prefix} Component B{i}"),
                        format!("{prefix} Component C{i}"),
                        format!("{prefix} Component D{i}")
                    ],
                    "correct_indices": [i % 4],
                    "rationale": format!("{prefix} explanation {i} describes the hardware behavior.")
                })
            })
            .collect();
        json!({
            "candidates": [{ "content": { "parts": [{ "text": json!({ "quiz_questions": qs }).to_string() }] } }]
        })
    };

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            client::sequence()
                .push(make_chunk_response("Chunk0"))
                .push(make_chunk_response("Chunk1")),
        )
        .prevent_stray_requests();

    app.workflow(GenerateStudyDeck::new(deck.id, user.id))
        .await
        .assert_completed();

    let sent = http.recorded();
    assert_eq!(sent.len(), 2);

    // Chunk 0 (Pages 1-7): no sparse pages -> text-only request (no inlineData PDF attachment)
    let req0_data = sent[0].0.data();
    let req0_parts = req0_data["contents"][0]["parts"].as_array().expect("parts");
    assert_eq!(req0_parts.len(), 1);
    assert!(req0_parts[0].get("inlineData").is_none());

    // Chunk 1 (Pages 8-14): contains sparse Page 10 -> attaches PDF inlineData & scopes prompt to Pages 8-14
    let req1_data = sent[1].0.data();
    let req1_parts = req1_data["contents"][0]["parts"].as_array().expect("parts");
    assert_eq!(req1_parts.len(), 2);
    assert_eq!(req1_parts[0]["inlineData"]["mimeType"], "application/pdf");
    let req1_prompt = req1_parts[1]["text"].as_str().unwrap_or("");
    assert!(req1_prompt.contains("Pages 8-14"));
    assert!(req1_prompt.contains("Focus STRICTLY on Pages 8-14"));

    let saved_questions = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .count()
        .await?;
    assert_eq!(saved_questions, 16);

    Ok(())
}

#[laravel::test]
async fn unnumbered_docx_quiz_bank_classifies_as_quiz_bank_chunks_without_overlap_and_uses_strict_1_to_1_prompt(
    _app: Application,
) -> laravel::Result<()> {
    let sections = [
        ("I. Digital System Design Concepts", 1..=12),
        ("II. HDL Fundamentals", 13..=18),
        ("III. FPGA Fundamentals", 19..=24),
        ("IV. Design Tools and Simulation", 25..=33),
        ("V. VHDL", 34..=39),
        ("VI. Verilog", 40..=50),
    ];

    let mut lines = Vec::new();
    for (heading, range) in sections {
        lines.push(heading.to_owned());
        for q_num in range {
            lines.push(format!(
                "In digital hardware topic {q_num}, the standardized module behavior is called the ________."
            ));
            lines.push(format!("A. Alpha concept {q_num}"));
            lines.push(format!("B. Beta concept {q_num}"));
            lines.push(format!("C. Gamma concept {q_num}"));
            lines.push(format!("D. Delta concept {q_num}"));
        }
    }
    let docx_extracted = lines.join("\n\n");

    assert_eq!(classify_text_profile(&docx_extracted), SourceProfile::QuizBank);

    let parser = DocumentParserService::new();
    let chunks = parser.chunk_quiz_bank_text(&docx_extracted, GEMINI_CHUNK_CHARS);
    assert_eq!(chunks.len(), 2);

    // Every single one of the 50 stems appears in exactly one chunk with zero overlap or split options.
    for q_num in 1..=50 {
        let stem = format!("In digital hardware topic {q_num},");
        let matches: Vec<usize> = chunks
            .iter()
            .enumerate()
            .filter_map(|(idx, c)| c.content.contains(&stem).then_some(idx))
            .collect();
        assert_eq!(matches.len(), 1, "question {q_num} should appear in exactly 1 chunk");
        let chunk_content = &chunks[matches[0]].content;
        assert!(chunk_content.contains(&format!("D. Delta concept {q_num}")));
    }

    let contexts = analyze_document_chunks(Some("HDL Final Exam Reviewer 2026"), &docx_extracted, &chunks);
    assert_eq!(contexts[0].document_profile, SourceProfile::QuizBank);
    assert_eq!(contexts[0].chunk_profile, SourceProfile::QuizBank);

    let targets = contexts[0].coverage_targets(&chunks[0].content, GenerationMode::QuizOnly, None);
    assert_eq!(targets.min_quiz, 0);
    assert_eq!(targets.quiz_floor, 0);

    let valid_payload = json!({
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "In digital hardware topic 1, the standardized module behavior is called the ________.",
                "options": ["Alpha concept 1", "Beta concept 1", "Gamma concept 1", "Delta concept 1"],
                "correct_indices": [1],
                "rationale": "Beta concept 1 defines the module behavior."
            }
        ]
    });

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            json!({
                "candidates": [{ "content": { "parts": [{ "text": valid_payload.to_string() }] } }]
            }),
        )
        .prevent_stray_requests();

    let google = GoogleAiStudioService::new();
    google
        .generate_study_material_with_context_and_usage(
            "AIzaQuizBankKey",
            "gemini-2.5-flash",
            &chunks[0].content,
            0,
            chunks.len(),
            GenerationMode::QuizOnly,
            &contexts[0],
        )
        .await?;

    http.assert_sent_count(1);
    let sent = http.recorded();
    let req_data = sent[0].0.data();
    let sys_prompt = req_data["systemInstruction"]["parts"][0]["text"].as_str().unwrap_or("");
    let user_prompt = req_data["contents"][0]["parts"][0]["text"].as_str().unwrap_or("");

    assert!(sys_prompt.contains("STRICT 1:1 EXTRACTION ONLY"));
    assert!(sys_prompt.contains("NEVER invent, synthesize, paraphrase, or add extra bonus questions"));
    assert!(user_prompt.contains("Explicit Quiz / Exam Bank"));
    assert!(!user_prompt.contains("Priority Keywords:"));
    assert!(!user_prompt.contains("Analytical Angles to Test:"));
    assert_eq!(req_data["generationConfig"]["temperature"], json!(0.15));

    Ok(())
}

#[test]
fn near_duplicate_dedupe_catches_reworded_and_truncated_quiz_duplicates_while_preserving_opposite_answer_pairs() {
    let vhdl_verilog_opts = vec![
        "Verilog is strongly typed, while VHDL is weakly typed.".to_owned(),
        "VHDL is strongly typed and verbose, while Verilog is weakly typed and compact.".to_owned(),
        "Both are strongly typed and verbose.".to_owned(),
        "Both are weakly typed and compact.".to_owned(),
    ];
    let q14 = QuizSignatureInput {
        question_type: QuizQuestionType::SingleChoice,
        question: "Which statement correctly compares VHDL and Verilog?",
        options: &vhdl_verilog_opts,
        correct_answer_text: vhdl_verilog_opts[1].clone(),
    };
    let q17 = QuizSignatureInput {
        question_type: QuizQuestionType::SingleChoice,
        question: "Which statement accurately compares VHDL and Verilog?",
        options: &vhdl_verilog_opts,
        correct_answer_text: vhdl_verilog_opts[1].clone(),
    };
    assert!(is_near_duplicate_quiz_question(&q17, &q14));

    let assign_opts = vec![
        "continuous assignment".to_owned(),
        "procedural assignment".to_owned(),
        "regular assignment".to_owned(),
        "explicit assignment".to_owned(),
    ];
    let q49 = QuizSignatureInput {
        question_type: QuizQuestionType::SingleChoice,
        question: "The Verilog statement assign y = a & b; is an example of a:",
        options: &assign_opts,
        correct_answer_text: "continuous assignment".to_owned(),
    };
    let q52 = QuizSignatureInput {
        question_type: QuizQuestionType::SingleChoice,
        question: "assign y = a & b; is an example of a:",
        options: &assign_opts,
        correct_answer_text: "continuous assignment".to_owned(),
    };
    assert!(is_near_duplicate_quiz_question(&q52, &q49));

    // Opposite-answer questions sharing the same 4 options must NEVER be collapsed.
    let methodology_opts = vec![
        "Top-down".to_owned(),
        "Bottom-up".to_owned(),
        "Left-to-right".to_owned(),
        "Right-to-left".to_owned(),
    ];
    let q5_bottom_up = QuizSignatureInput {
        question_type: QuizQuestionType::SingleChoice,
        question: "This design methodology begins by creating the smallest, most basic modules, which are then integrated into higher-level subsystems and eventually the entire system.",
        options: &methodology_opts,
        correct_answer_text: "Bottom-up".to_owned(),
    };
    let q6_top_down = QuizSignatureInput {
        question_type: QuizQuestionType::SingleChoice,
        question: "This design methodology defines the top-level block first, then breaks it down into sub-blocks and leaf cells.",
        options: &methodology_opts,
        correct_answer_text: "Top-down".to_owned(),
    };
    assert!(!is_near_duplicate_quiz_question(&q6_top_down, &q5_bottom_up));
}
