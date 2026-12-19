use laravel::db;
use laravel::model::{row, update};
use laravel::prelude::*;
use laravel::queue::Queueable;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::task;
use laravel::workflow::{self, Run, workflow};
use serde::{Deserialize, Serialize};

use crate::actions::deck_items::{self, NewFlashcardItem, NewQuizQuestionItem};
use crate::events::{DeckGenerationNotified, DeckGenerationProgressed, DeckNoticeLevel};
use crate::models::{
    AiChunkCache, AiProvider, AiSetting, Deck, DeckStatus, Flashcard, GenerationMode, QuizQuestion, QuizQuestionType,
    Source, SourceKind,
};
use crate::services::ai::{
    GeneratedChunkMaterial, GenerationOptions, ImageInput, QuizSignatureInput, TokenUsage, detect_image_mime_type,
    format_photo_citation, format_source_citation, generated_question_correct_answer_text, is_near_duplicate_flashcard,
    is_near_duplicate_quiz_question, photo_batch_cache_hash_with_options, quiz_question_correct_answer_text,
    text_chunk_cache_hash_with_generation_options,
};
use crate::services::document_parser::{
    DEFAULT_CHUNK_CHARS, DEFAULT_OVERLAP_CHARS, DocumentParserService, GEMINI_CHUNK_CHARS, GEMINI_LECTURE_CHUNK_CHARS,
    GEMINI_MAX_SECTIONS_PER_CHUNK, GEMINI_OVERLAP_CHARS, LECTURE_OVERLAP_CHARS, MAX_VISUAL_PDF_BYTES,
    MAX_VISUAL_PDF_PAGES, OLLAMA_LECTURE_CHUNK_CHARS, OLLAMA_MAX_SECTIONS_PER_CHUNK, TextChunk,
};
use crate::services::google_ai_studio::{GoogleAiStudioError, GoogleAiStudioService, PdfAttachment};
use crate::services::ollama::{OllamaError, OllamaService};
use crate::services::openai_compatible::{OpenAiCompatibleError, OpenAiCompatibleService};
use crate::services::study_analyzer::{self, ChunkAnalysisContext, SourceProfile};

const GEMINI_PHOTOS_PER_BATCH: usize = 3;
const OLLAMA_PHOTOS_PER_BATCH: usize = 2;
const MAX_STORED_PHOTO_BYTES: u64 = 12 * 1024 * 1024;
const SLOW_GENERATION_NOTICE_AFTER: std::time::Duration = std::time::Duration::from_secs(45);

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PhotoRef {
    index: usize,
    storage_path: String,
    original_filename: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PhotoBatch {
    index: usize,
    photo_start_index: usize,
    photos: Vec<PhotoRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PreparedPdfSource {
    storage_path: String,
    content_sha256: String,
    sparse_pages: Vec<u32>,
    is_scanned: bool,
}

#[derive(db::FromRow)]
struct MaxChunkRow {
    max_idx: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PreparedGeneration {
    #[serde(default)]
    deck_title: String,
    ai_provider: AiProvider,
    ollama_base_url: String,
    #[serde(default)]
    openai_base_url: String,
    model_name: String,
    #[serde(default)]
    generation_mode: GenerationMode,
    #[serde(default)]
    generation_options: GenerationOptions,
    #[serde(default)]
    chunk_index_offset: i32,
    #[serde(default)]
    chunks: Vec<TextChunk>,
    #[serde(default)]
    chunk_contexts: Vec<ChunkAnalysisContext>,
    #[serde(default)]
    chunk_citations: Vec<Option<String>>,
    #[serde(default)]
    chunk_pdf_source_index: Vec<Option<usize>>,
    #[serde(default)]
    pdf_sources: Vec<PreparedPdfSource>,
    #[serde(default)]
    photo_batches: Vec<PhotoBatch>,
    #[serde(default)]
    photo_batch_citations: Vec<Option<String>>,
    #[serde(default)]
    total_photos: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ChunkStepOutput {
    material: GeneratedChunkMaterial,
    usage_prompt_tokens: i32,
    usage_output_tokens: i32,
    content_hash: String,
    cache_hit: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WavePersistItem {
    unit_position: usize,
    persisted_chunk_idx: i32,
    source_citation: Option<String>,
    output: ChunkStepOutput,
}

#[derive(Queueable)]
pub struct GenerateStudyDeck {
    pub deck_id: u64,
    pub user_id: u64,
    pub append: bool,
    pub mode_override: Option<GenerationMode>,
    pub source_ids: Vec<u64>,
}

impl GenerateStudyDeck {
    pub fn new(deck_id: u64, user_id: u64) -> Self {
        Self {
            deck_id,
            user_id,
            append: false,
            mode_override: None,
            source_ids: Vec::new(),
        }
    }
}

#[workflow(name = "decks.generate")]
impl GenerateStudyDeck {
    async fn handle(
        self,
        run: &Run,
        ollama: Inject<OllamaService>,
        google_ai: Inject<GoogleAiStudioService>,
        openai: Inject<OpenAiCompatibleService>,
        parser: Inject<DocumentParserService>,
    ) -> laravel::Result<()> {
        run.set_attribute("deck_id", self.deck_id.to_string());
        run.set_attribute("phase", "extracting");

        let prepared = run
            .step("extract-and-chunk", self.extract_and_chunk(&parser))
            .tries(2)
            .backoff([3.seconds()])
            .timeout(2.minutes())
            .await?;

        let total_units = prepared.photo_batches.len() + prepared.chunks.len();
        let concurrency = provider_concurrency(prepared.ai_provider);

        run.set_attribute("total_chunks", total_units.to_string());
        run.set_attribute("ai_provider", prepared.ai_provider.label());
        run.set_attribute("generation_mode", prepared.generation_mode.as_str());
        run.set_attribute("phase", "generating");

        if !prepared.photo_batches.is_empty() {
            run.set_attribute("source_type", "photos");
            run.set_attribute("source_profile", "photos");

            for (wave_idx, wave) in prepared.photo_batches.chunks(concurrency).enumerate() {
                let outputs: Vec<ChunkStepOutput> = match wave {
                    [b0] => {
                        let out0 = run
                            .step(
                                format!("process-photo-batch-{}", b0.index),
                                self.process_photo_batch_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    b0,
                                    b0.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(8.minutes())
                            .await?;
                        vec![out0]
                    }
                    [b0, b1] => {
                        let (out0, out1) = task::try_join!(
                            run.step(
                                format!("process-photo-batch-{}", b0.index),
                                self.process_photo_batch_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    b0,
                                    b0.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(8.minutes()),
                            run.step(
                                format!("process-photo-batch-{}", b1.index),
                                self.process_photo_batch_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    b1,
                                    b1.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(8.minutes()),
                        )?;
                        vec![out0, out1]
                    }
                    [b0, b1, b2] => {
                        let (out0, out1, out2) = task::try_join!(
                            run.step(
                                format!("process-photo-batch-{}", b0.index),
                                self.process_photo_batch_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    b0,
                                    b0.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(8.minutes()),
                            run.step(
                                format!("process-photo-batch-{}", b1.index),
                                self.process_photo_batch_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    b1,
                                    b1.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(8.minutes()),
                            run.step(
                                format!("process-photo-batch-{}", b2.index),
                                self.process_photo_batch_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    b2,
                                    b2.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(8.minutes()),
                        )?;
                        vec![out0, out1, out2]
                    }
                    _ => unreachable!("photo wave size exceeds max concurrency 3"),
                };

                let wave_items: Vec<WavePersistItem> = wave
                    .iter()
                    .zip(outputs)
                    .map(|(batch, output)| {
                        let unit_position = batch.index;
                        let persisted_chunk_idx = prepared.chunk_index_offset + unit_position as i32;
                        let citation = prepared.photo_batch_citations.get(batch.index).cloned().flatten();
                        WavePersistItem {
                            unit_position,
                            persisted_chunk_idx,
                            source_citation: citation,
                            output,
                        }
                    })
                    .collect();

                run.step(
                    format!("persist-photo-wave-{wave_idx}"),
                    self.persist_wave_materials(&prepared, wave_items, total_units),
                )
                .tries(2)
                .await?;
            }
        }

        if !prepared.chunks.is_empty() {
            let source_profile = prepared
                .chunk_contexts
                .first()
                .map(|ctx| ctx.document_profile.as_str())
                .unwrap_or("lecture_document");
            run.set_attribute("source_profile", source_profile);

            let photo_offset = prepared.photo_batches.len();

            for (wave_idx, wave) in prepared.chunks.chunks(concurrency).enumerate() {
                let outputs: Vec<ChunkStepOutput> = match wave {
                    [c0] => {
                        let out0 = run
                            .step(
                                format!("process-chunk-{}", c0.index),
                                self.process_chunk_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    c0,
                                    photo_offset + c0.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(7.minutes())
                            .await?;
                        vec![out0]
                    }
                    [c0, c1] => {
                        let (out0, out1) = task::try_join!(
                            run.step(
                                format!("process-chunk-{}", c0.index),
                                self.process_chunk_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    c0,
                                    photo_offset + c0.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(7.minutes()),
                            run.step(
                                format!("process-chunk-{}", c1.index),
                                self.process_chunk_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    c1,
                                    photo_offset + c1.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(7.minutes()),
                        )?;
                        vec![out0, out1]
                    }
                    [c0, c1, c2] => {
                        let (out0, out1, out2) = task::try_join!(
                            run.step(
                                format!("process-chunk-{}", c0.index),
                                self.process_chunk_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    c0,
                                    photo_offset + c0.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(7.minutes()),
                            run.step(
                                format!("process-chunk-{}", c1.index),
                                self.process_chunk_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    c1,
                                    photo_offset + c1.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(7.minutes()),
                            run.step(
                                format!("process-chunk-{}", c2.index),
                                self.process_chunk_step(
                                    &ollama,
                                    &google_ai,
                                    &openai,
                                    &prepared,
                                    c2,
                                    photo_offset + c2.index,
                                    total_units,
                                ),
                            )
                            .tries(3)
                            .backoff([5.seconds(), 15.seconds()])
                            .timeout(7.minutes()),
                        )?;
                        vec![out0, out1, out2]
                    }
                    _ => unreachable!("chunk wave size exceeds max concurrency 3"),
                };

                let wave_items: Vec<WavePersistItem> = wave
                    .iter()
                    .zip(outputs)
                    .map(|(chunk, output)| {
                        let unit_position = photo_offset + chunk.index;
                        let persisted_chunk_idx = prepared.chunk_index_offset + unit_position as i32;
                        let citation = prepared.chunk_citations.get(chunk.index).cloned().flatten();
                        WavePersistItem {
                            unit_position,
                            persisted_chunk_idx,
                            source_citation: citation,
                            output,
                        }
                    })
                    .collect();

                run.step(
                    format!("persist-chunk-wave-{wave_idx}"),
                    self.persist_wave_materials(&prepared, wave_items, total_units),
                )
                .tries(2)
                .await?;
            }
        }

        run.set_attribute("phase", "finalizing");
        run.step("finalize-deck", self.finalize_deck(total_units as i32))
            .tries(2)
            .await?;

        Ok(())
    }

    async fn failed(self, error: &laravel::Error) {
        let message = error.to_string();
        let trimmed: String = message.chars().take(500).collect();

        if let Ok(Some(mut deck)) = Deck::find(self.deck_id).await {
            let _ = update!(deck {
                status: DeckStatus::Failed,
                error_message: Some(trimmed.clone()),
            })
            .await;

            self.broadcast_progress(DeckStatus::Failed, deck.completed_chunks, deck.total_chunks)
                .await;

            let (code, title) = classify_failure_message(&trimmed);
            let notice_message = format!("\"{}\": {}", deck.title, trimmed);
            self.broadcast_notice(&deck.title, DeckNoticeLevel::Error, code, title, &notice_message, false)
                .await;
        }
    }
}

impl GenerateStudyDeck {
    async fn extract_and_chunk(&self, parser: &DocumentParserService) -> laravel::Result<PreparedGeneration> {
        let mut deck = Deck::find_or_fail(self.deck_id).await?;
        let mut source_query = Source::query().filter(Source::deck_id.eq(deck.id));
        if !self.source_ids.is_empty() {
            source_query = source_query.filter(Source::id.is_in(&self.source_ids));
        }
        let sources = source_query.order_by(Source::id.asc()).get().await?;

        if sources.is_empty() {
            return Err(workflow::fatal(laravel::Error::msg("Deck has no study sources.")));
        }

        let settings = AiSetting::resolved().await?;
        let ai_provider = deck.ai_provider;
        let generation_mode = self.mode_override.unwrap_or(deck.generation_mode);
        let generation_options = GenerationOptions::from_deck(&deck);
        let model_name = if deck.model_name.trim().is_empty() {
            settings.default_model_for(ai_provider).to_owned()
        } else {
            deck.model_name.clone()
        };

        let chunk_index_offset = if self.append {
            let deck_id = deck.id;
            let rows: Vec<MaxChunkRow> = db::query!(
                "SELECT MAX(idx) AS max_idx FROM ( \
                    SELECT source_chunk_index AS idx FROM flashcards WHERE deck_id = {deck_id} \
                    UNION ALL \
                    SELECT source_chunk_index AS idx FROM quiz_questions WHERE deck_id = {deck_id} \
                )"
            )
            .select_as()
            .await?;
            rows.into_iter()
                .next()
                .and_then(|row| row.max_idx)
                .map(|max_idx| (max_idx + 1).max(0) as i32)
                .unwrap_or(0)
        } else {
            0
        };

        let mut image_sources = Vec::new();
        let mut text_sources = Vec::new();
        for source in sources {
            if source.kind == SourceKind::Image {
                image_sources.push(source);
            } else {
                text_sources.push(source);
            }
        }

        let mut photo_batches = Vec::new();
        let mut photo_batch_citations = Vec::new();
        let mut total_photos = 0usize;

        if !image_sources.is_empty() {
            let mut photo_refs = Vec::with_capacity(image_sources.len());
            for (idx, source) in image_sources.iter().enumerate() {
                let path = source.storage_path.clone().ok_or_else(|| {
                    workflow::fatal(laravel::Error::msg(format!(
                        "Uploaded file path is missing for photo #{}.",
                        idx + 1
                    )))
                })?;
                let mut file = storage::read_stream(&path).await.map_err(workflow::fatal)?;
                let mut header = Vec::with_capacity(16);
                while let Some(chunk) = file.stream.try_next().await.map_err(workflow::fatal)? {
                    let remaining = 16usize.saturating_sub(header.len());
                    if remaining == 0 {
                        break;
                    }
                    let take = chunk.len().min(remaining);
                    header.extend_from_slice(&chunk[..take]);
                    if header.len() >= 16 {
                        break;
                    }
                }
                if detect_image_mime_type(&header).is_none() {
                    return Err(workflow::fatal(laravel::Error::msg(format!(
                        "Photo #{} is not a supported JPEG, PNG, or WebP image.",
                        idx + 1
                    ))));
                }
                photo_refs.push(PhotoRef {
                    index: idx,
                    storage_path: path,
                    original_filename: source.original_filename.clone(),
                });
            }

            let batch_size = match ai_provider {
                AiProvider::GoogleAiStudio | AiProvider::OpenAiCompatible => GEMINI_PHOTOS_PER_BATCH,
                AiProvider::Ollama => OLLAMA_PHOTOS_PER_BATCH,
            };
            total_photos = photo_refs.len();
            photo_batches = photo_refs
                .chunks(batch_size)
                .enumerate()
                .map(|(batch_index, slice)| {
                    let start = batch_index * batch_size;
                    photo_batch_citations.push(Some(format_photo_citation(start, slice.len())));
                    PhotoBatch {
                        index: batch_index,
                        photo_start_index: start,
                        photos: slice.to_vec(),
                    }
                })
                .collect();
        }

        let mut all_chunks = Vec::new();
        let mut all_chunk_contexts = Vec::new();
        let mut chunk_citations = Vec::new();
        let mut chunk_pdf_source_index = Vec::new();
        let mut pdf_sources = Vec::new();
        let mut extracted_updates: Vec<(Source, String, i32)> = Vec::new();

        for source in text_sources {
            let (extracted, chunks, chunk_contexts, pdf_source, is_slide_deck) = if source.kind == SourceKind::Pdf {
                let (pdf, byte_len, sha256) = parser.extract_pdf(&source).await.map_err(workflow::fatal)?;
                let can_attach_visual_pdf = ai_provider == AiProvider::GoogleAiStudio
                    && usize::try_from(pdf.page_count).unwrap_or(usize::MAX) <= MAX_VISUAL_PDF_PAGES
                    && (byte_len as u64) <= MAX_VISUAL_PDF_BYTES;

                if pdf.is_scanned {
                    if !can_attach_visual_pdf {
                        return Err(workflow::fatal(laravel::Error::msg(
                            "This PDF appears to contain scanned images with no extractable text. Switch to Google AI Studio or upload photos of the pages instead.",
                        )));
                    }

                    let chunks =
                        DocumentParserService::build_page_range_chunks(pdf.page_count, GEMINI_MAX_SECTIONS_PER_CHUNK);
                    if chunks.is_empty() {
                        return Err(workflow::fatal(laravel::Error::msg(
                            "Source PDF produced zero study chunks.",
                        )));
                    }
                    let document_outline: Vec<String> = chunks.iter().map(|c| c.content.clone()).collect();
                    let contexts = chunks
                        .iter()
                        .map(|chunk| ChunkAnalysisContext {
                            deck_title: Some(deck.title.clone()),
                            document_profile: SourceProfile::LectureDocument,
                            chunk_profile: SourceProfile::LectureDocument,
                            document_outline: document_outline.clone(),
                            active_section: Some(chunk.content.clone()),
                            priority_keywords: Vec::new(),
                            key_relationships: Vec::new(),
                            analytical_focuses: Vec::new(),
                        })
                        .collect();

                    let pdf_meta = source.storage_path.clone().map(|storage_path| PreparedPdfSource {
                        storage_path,
                        content_sha256: sha256,
                        sparse_pages: pdf.sparse_pages,
                        is_scanned: true,
                    });

                    (pdf.text, chunks, contexts, pdf_meta, pdf.is_slide_deck)
                } else {
                    if pdf.text.trim().is_empty() {
                        return Err(workflow::fatal(laravel::Error::msg(
                            "The study source has no readable content.",
                        )));
                    }
                    let document_profile = study_analyzer::classify_text_profile(&pdf.text);
                    let (chunk_chars, overlap_chars, max_sections) =
                        chunk_plan(ai_provider, document_profile, pdf.is_slide_deck);
                    let chunks = if document_profile == SourceProfile::QuizBank {
                        parser.chunk_quiz_bank_text(&pdf.text, chunk_chars)
                    } else {
                        parser.chunk_document_text(&pdf.text, chunk_chars, overlap_chars, max_sections)
                    };
                    if chunks.is_empty() {
                        return Err(workflow::fatal(laravel::Error::msg(
                            "Source text produced zero study chunks.",
                        )));
                    }
                    let chunk_contexts = study_analyzer::analyze_document_chunks(Some(&deck.title), &pdf.text, &chunks);
                    let use_visual = can_attach_visual_pdf && !pdf.sparse_pages.is_empty();
                    let pdf_meta = if use_visual {
                        source.storage_path.clone().map(|storage_path| PreparedPdfSource {
                            storage_path,
                            content_sha256: sha256,
                            sparse_pages: pdf.sparse_pages,
                            is_scanned: false,
                        })
                    } else {
                        None
                    };

                    (pdf.text, chunks, chunk_contexts, pdf_meta, pdf.is_slide_deck)
                }
            } else {
                let extracted = parser.extract_text(&source).await.map_err(workflow::fatal)?;
                let document_profile = study_analyzer::classify_text_profile(&extracted);
                let is_slide_deck = matches!(source.kind, SourceKind::Pptx | SourceKind::Ppt)
                    || DocumentParserService::has_slide_or_page_sections(&extracted);
                let (chunk_chars, overlap_chars, max_sections) =
                    chunk_plan(ai_provider, document_profile, is_slide_deck);
                let chunks = if document_profile == SourceProfile::QuizBank {
                    parser.chunk_quiz_bank_text(&extracted, chunk_chars)
                } else {
                    parser.chunk_document_text(&extracted, chunk_chars, overlap_chars, max_sections)
                };
                if chunks.is_empty() {
                    return Err(workflow::fatal(laravel::Error::msg(
                        "Source text produced zero study chunks.",
                    )));
                }
                let chunk_contexts = study_analyzer::analyze_document_chunks(Some(&deck.title), &extracted, &chunks);
                let slide_markers = matches!(source.kind, SourceKind::Pptx | SourceKind::Ppt)
                    || extracted.lines().any(|l| l.trim().starts_with("Slide "));

                (extracted, chunks, chunk_contexts, None, slide_markers)
            };

            let pdf_idx = pdf_source.map(|meta| {
                let idx = pdf_sources.len();
                pdf_sources.push(meta);
                idx
            });

            let char_count = extracted.chars().count() as i32;
            extracted_updates.push((source, extracted, char_count));

            for (mut chunk, context) in chunks.into_iter().zip(chunk_contexts) {
                chunk.index = all_chunks.len();
                let citation = format_source_citation(chunk.page_range, is_slide_deck);
                all_chunks.push(chunk);
                all_chunk_contexts.push(context);
                chunk_citations.push(citation);
                chunk_pdf_source_index.push(pdf_idx);
            }
        }

        let total_units = (photo_batches.len() + all_chunks.len()) as i32;
        if total_units == 0 {
            return Err(workflow::fatal(laravel::Error::msg(
                "Study sources produced zero processable units.",
            )));
        }

        db::transaction(async |_| {
            for (mut source, extracted, char_count) in extracted_updates {
                update!(source {
                    extracted_text: Some(extracted),
                    char_count,
                })
                .await?;
            }

            update!(deck {
                status: DeckStatus::Processing,
                total_chunks: total_units,
                completed_chunks: 0,
                error_message: None::<String>,
            })
            .await?;

            Ok(())
        })
        .await?;

        self.broadcast_progress(DeckStatus::Processing, 0, total_units).await;

        Ok(PreparedGeneration {
            deck_title: deck.title,
            ai_provider,
            ollama_base_url: settings.ollama_base_url,
            openai_base_url: settings.openai_base_url,
            model_name,
            generation_mode,
            generation_options,
            chunk_index_offset,
            chunks: all_chunks,
            chunk_contexts: all_chunk_contexts,
            chunk_citations,
            chunk_pdf_source_index,
            pdf_sources,
            photo_batches,
            photo_batch_citations,
            total_photos,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn process_photo_batch_step(
        &self,
        ollama: &OllamaService,
        google_ai: &GoogleAiStudioService,
        openai: &OpenAiCompatibleService,
        prepared: &PreparedGeneration,
        batch: &PhotoBatch,
        unit_position: usize,
        total_units: usize,
    ) -> laravel::Result<ChunkStepOutput> {
        let mut images = Vec::with_capacity(batch.photos.len());
        for photo in &batch.photos {
            let bytes = storage::get_with_limit(&photo.storage_path, MAX_STORED_PHOTO_BYTES)
                .await
                .map_err(workflow::fatal)?;
            let mime_type = detect_image_mime_type(&bytes).ok_or_else(|| {
                workflow::fatal(laravel::Error::msg(format!(
                    "Photo #{} is not a supported JPEG, PNG, or WebP image.",
                    photo.index + 1
                )))
            })?;
            images.push(ImageInput {
                mime_type: mime_type.to_owned(),
                bytes: bytes.to_vec(),
                label: photo.original_filename.clone(),
            });
        }

        let content_hash = photo_batch_cache_hash_with_options(&images, &prepared.generation_options);
        if let Some(cached) = self.find_cached_chunk(&content_hash, prepared).await? {
            return Ok(ChunkStepOutput {
                material: cached.payload.0,
                usage_prompt_tokens: cached.prompt_tokens,
                usage_output_tokens: cached.output_tokens,
                content_hash,
                cache_hit: true,
            });
        }

        let photo_batch_total = prepared.photo_batches.len().max(1);
        let (generated, usage) = match prepared.ai_provider {
            AiProvider::Ollama => {
                let result = self
                    .run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        unit_position,
                        total_units,
                        prepared.ai_provider,
                        &prepared.model_name,
                        ollama.generate_study_material_from_images_with_options_and_usage(
                            &prepared.ollama_base_url,
                            &prepared.model_name,
                            &images,
                            batch.photo_start_index,
                            prepared.total_photos,
                            batch.index,
                            photo_batch_total,
                            prepared.generation_mode,
                            &prepared.generation_options,
                        ),
                    )
                    .await;

                match result {
                    Ok(output) => output,
                    Err(
                        err @ (OllamaError::ModelNotFound { .. }
                        | OllamaError::InvalidBaseUrl { .. }
                        | OllamaError::VisionNotSupported { .. }),
                    ) => {
                        return Err(workflow::fatal(err));
                    }
                    Err(err) => {
                        let (code, title, message) = classify_ollama_retry_notice(&prepared.deck_title, &err);
                        self.report_retry_warning(&prepared.deck_title, code, title, &message)
                            .await;
                        return Err(err.into());
                    }
                }
            }
            AiProvider::GoogleAiStudio => {
                // Resolve the API key inside the step so secrets are never persisted in workflow_steps...
                let settings = AiSetting::resolved().await?;
                let Some(api_key) = settings.google_ai_api_key else {
                    return Err(workflow::fatal(GoogleAiStudioError::MissingApiKey));
                };

                let result = self
                    .run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        unit_position,
                        total_units,
                        prepared.ai_provider,
                        &prepared.model_name,
                        google_ai.generate_study_material_from_images_with_options_and_usage(
                            &api_key,
                            &prepared.model_name,
                            &images,
                            batch.photo_start_index,
                            prepared.total_photos,
                            batch.index,
                            photo_batch_total,
                            prepared.generation_mode,
                            &prepared.generation_options,
                        ),
                    )
                    .await;

                match result {
                    Ok(output) => output,
                    Err(
                        err @ (GoogleAiStudioError::MissingApiKey
                        | GoogleAiStudioError::InvalidApiKey { .. }
                        | GoogleAiStudioError::ModelNotFound { .. }
                        | GoogleAiStudioError::InvalidBaseUrl { .. }
                        | GoogleAiStudioError::InvalidModel { .. }),
                    ) => {
                        return Err(workflow::fatal(err));
                    }
                    Err(err) => {
                        let (code, title, message) = classify_google_ai_retry_notice(&prepared.deck_title, &err);
                        self.report_retry_warning(&prepared.deck_title, code, title, &message)
                            .await;
                        return Err(err.into());
                    }
                }
            }
            AiProvider::OpenAiCompatible => {
                let settings = AiSetting::resolved().await?;
                let api_key = settings.openai_api_key;
                let base_url = if prepared.openai_base_url.trim().is_empty() {
                    settings.openai_base_url
                } else {
                    prepared.openai_base_url.clone()
                };

                let result = self
                    .run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        unit_position,
                        total_units,
                        prepared.ai_provider,
                        &prepared.model_name,
                        openai.generate_study_material_from_images_with_options_and_usage(
                            &base_url,
                            api_key.as_deref(),
                            &prepared.model_name,
                            &images,
                            batch.photo_start_index,
                            prepared.total_photos,
                            batch.index,
                            photo_batch_total,
                            prepared.generation_mode,
                            &prepared.generation_options,
                        ),
                    )
                    .await;

                match result {
                    Ok(output) => output,
                    Err(
                        err @ (OpenAiCompatibleError::InvalidBaseUrl { .. }
                        | OpenAiCompatibleError::InvalidModel
                        | OpenAiCompatibleError::InvalidApiKey { .. }
                        | OpenAiCompatibleError::ModelNotFound { .. }),
                    ) => {
                        return Err(workflow::fatal(err));
                    }
                    Err(err) => {
                        let (code, title, message) = classify_openai_retry_notice(&prepared.deck_title, &err);
                        self.report_retry_warning(&prepared.deck_title, code, title, &message)
                            .await;
                        return Err(err.into());
                    }
                }
            }
        };

        Ok(ChunkStepOutput {
            material: generated,
            usage_prompt_tokens: usage.prompt_tokens,
            usage_output_tokens: usage.output_tokens,
            content_hash,
            cache_hit: false,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn process_chunk_step(
        &self,
        ollama: &OllamaService,
        google_ai: &GoogleAiStudioService,
        openai: &OpenAiCompatibleService,
        prepared: &PreparedGeneration,
        chunk: &TextChunk,
        unit_position: usize,
        total_units: usize,
    ) -> laravel::Result<ChunkStepOutput> {
        let context = prepared
            .chunk_contexts
            .get(chunk.index)
            .cloned()
            .unwrap_or_else(|| study_analyzer::analyze_chunk_standalone(&chunk.content));

        let pdf_source = prepared
            .chunk_pdf_source_index
            .get(chunk.index)
            .copied()
            .flatten()
            .and_then(|idx| prepared.pdf_sources.get(idx));

        let visual_pdf_range = if prepared.ai_provider == AiProvider::GoogleAiStudio
            && let Some(pdf_meta) = pdf_source
        {
            chunk.page_range.filter(|&(start, end)| {
                pdf_meta.is_scanned || pdf_meta.sparse_pages.iter().any(|&page| page >= start && page <= end)
            })
        } else {
            None
        };

        let pdf_visual_sig = match (visual_pdf_range, pdf_source) {
            (Some((start, end)), Some(pdf_meta)) => Some((pdf_meta.content_sha256.as_str(), start, end)),
            _ => None,
        };
        let content_hash = text_chunk_cache_hash_with_generation_options(
            &chunk.content,
            &context,
            pdf_visual_sig,
            &prepared.generation_options,
        );
        if let Some(cached) = self.find_cached_chunk(&content_hash, prepared).await? {
            return Ok(ChunkStepOutput {
                material: cached.payload.0,
                usage_prompt_tokens: cached.prompt_tokens,
                usage_output_tokens: cached.output_tokens,
                content_hash,
                cache_hit: true,
            });
        }

        let text_chunk_total = prepared.chunks.len().max(1);
        let (generated, usage) = match prepared.ai_provider {
            AiProvider::Ollama => {
                let result = self
                    .run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        unit_position,
                        total_units,
                        prepared.ai_provider,
                        &prepared.model_name,
                        ollama.generate_study_material_with_options_and_usage(
                            &prepared.ollama_base_url,
                            &prepared.model_name,
                            &chunk.content,
                            chunk.index,
                            text_chunk_total,
                            prepared.generation_mode,
                            &context,
                            &prepared.generation_options,
                        ),
                    )
                    .await;

                match result {
                    Ok(output) => output,
                    Err(err @ (OllamaError::ModelNotFound { .. } | OllamaError::InvalidBaseUrl { .. })) => {
                        return Err(workflow::fatal(err));
                    }
                    Err(err) => {
                        let (code, title, message) = classify_ollama_retry_notice(&prepared.deck_title, &err);
                        self.report_retry_warning(&prepared.deck_title, code, title, &message)
                            .await;
                        return Err(err.into());
                    }
                }
            }
            AiProvider::GoogleAiStudio => {
                // Resolve the API key inside the step so secrets are never persisted in workflow_steps...
                let settings = AiSetting::resolved().await?;
                let Some(api_key) = settings.google_ai_api_key else {
                    return Err(workflow::fatal(GoogleAiStudioError::MissingApiKey));
                };

                let result = if let (Some((page_start, page_end)), Some(pdf_meta)) = (visual_pdf_range, pdf_source) {
                    let pdf_bytes = storage::get_with_limit(&pdf_meta.storage_path, MAX_VISUAL_PDF_BYTES)
                        .await
                        .map_err(workflow::fatal)?;
                    let attachment = PdfAttachment {
                        bytes: pdf_bytes.to_vec(),
                        page_start,
                        page_end,
                    };
                    self.run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        unit_position,
                        total_units,
                        prepared.ai_provider,
                        &prepared.model_name,
                        google_ai.generate_study_material_for_pdf_chunk_with_options_and_usage(
                            &api_key,
                            &prepared.model_name,
                            &chunk.content,
                            chunk.index,
                            text_chunk_total,
                            prepared.generation_mode,
                            &context,
                            &attachment,
                            &prepared.generation_options,
                        ),
                    )
                    .await
                } else {
                    self.run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        unit_position,
                        total_units,
                        prepared.ai_provider,
                        &prepared.model_name,
                        google_ai.generate_study_material_with_options_and_usage(
                            &api_key,
                            &prepared.model_name,
                            &chunk.content,
                            chunk.index,
                            text_chunk_total,
                            prepared.generation_mode,
                            &context,
                            &prepared.generation_options,
                        ),
                    )
                    .await
                };

                match result {
                    Ok(output) => output,
                    Err(
                        err @ (GoogleAiStudioError::MissingApiKey
                        | GoogleAiStudioError::InvalidApiKey { .. }
                        | GoogleAiStudioError::ModelNotFound { .. }
                        | GoogleAiStudioError::InvalidBaseUrl { .. }
                        | GoogleAiStudioError::InvalidModel { .. }),
                    ) => {
                        return Err(workflow::fatal(err));
                    }
                    Err(err) => {
                        let (code, title, message) = classify_google_ai_retry_notice(&prepared.deck_title, &err);
                        self.report_retry_warning(&prepared.deck_title, code, title, &message)
                            .await;
                        return Err(err.into());
                    }
                }
            }
            AiProvider::OpenAiCompatible => {
                let settings = AiSetting::resolved().await?;
                let api_key = settings.openai_api_key;
                let base_url = if prepared.openai_base_url.trim().is_empty() {
                    settings.openai_base_url
                } else {
                    prepared.openai_base_url.clone()
                };

                let result = self
                    .run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        unit_position,
                        total_units,
                        prepared.ai_provider,
                        &prepared.model_name,
                        openai.generate_study_material_with_options_and_usage(
                            &base_url,
                            api_key.as_deref(),
                            &prepared.model_name,
                            &chunk.content,
                            chunk.index,
                            text_chunk_total,
                            prepared.generation_mode,
                            &context,
                            &prepared.generation_options,
                        ),
                    )
                    .await;

                match result {
                    Ok(output) => output,
                    Err(
                        err @ (OpenAiCompatibleError::InvalidBaseUrl { .. }
                        | OpenAiCompatibleError::InvalidModel
                        | OpenAiCompatibleError::InvalidApiKey { .. }
                        | OpenAiCompatibleError::ModelNotFound { .. }),
                    ) => {
                        return Err(workflow::fatal(err));
                    }
                    Err(err) => {
                        let (code, title, message) = classify_openai_retry_notice(&prepared.deck_title, &err);
                        self.report_retry_warning(&prepared.deck_title, code, title, &message)
                            .await;
                        return Err(err.into());
                    }
                }
            }
        };

        Ok(ChunkStepOutput {
            material: generated,
            usage_prompt_tokens: usage.prompt_tokens,
            usage_output_tokens: usage.output_tokens,
            content_hash,
            cache_hit: false,
        })
    }

    async fn find_cached_chunk(
        &self,
        content_hash: &str,
        prepared: &PreparedGeneration,
    ) -> laravel::Result<Option<AiChunkCache>> {
        let Some(cached) = AiChunkCache::first_where(
            AiChunkCache::user_id.eq(self.user_id)
                & AiChunkCache::content_hash.eq(content_hash)
                & AiChunkCache::ai_provider.eq(prepared.ai_provider)
                & AiChunkCache::model_name.eq(&prepared.model_name)
                & AiChunkCache::generation_mode.eq(prepared.generation_mode),
        )
        .await?
        else {
            return Ok(None);
        };

        tracing::info!(
            deck_id = self.deck_id,
            content_hash,
            ai_provider = prepared.ai_provider.label(),
            model = %prepared.model_name,
            "Reusing cached AI chunk study material"
        );

        Ok(Some(cached))
    }

    async fn store_cached_chunk(
        &self,
        content_hash: &str,
        prepared: &PreparedGeneration,
        generated: &GeneratedChunkMaterial,
        usage: TokenUsage,
    ) {
        let payload = db::Json(generated.clone());
        let rows = row!([AiChunkCache {
            user_id: self.user_id,
            content_hash: content_hash.to_owned(),
            ai_provider: prepared.ai_provider,
            model_name: prepared.model_name.clone(),
            generation_mode: prepared.generation_mode,
            payload,
            prompt_tokens: usage.prompt_tokens,
            output_tokens: usage.output_tokens,
        }]);

        if let Err(err) = AiChunkCache::upsert(
            rows,
            (
                AiChunkCache::user_id,
                AiChunkCache::content_hash,
                AiChunkCache::ai_provider,
                AiChunkCache::model_name,
                AiChunkCache::generation_mode,
            ),
            (
                AiChunkCache::payload,
                AiChunkCache::prompt_tokens,
                AiChunkCache::output_tokens,
            ),
        )
        .await
        {
            tracing::warn!(
                deck_id = self.deck_id,
                content_hash,
                error = %err,
                "Failed to persist AI chunk cache entry"
            );
        }
    }

    async fn persist_wave_materials(
        &self,
        prepared: &PreparedGeneration,
        items: Vec<WavePersistItem>,
        total_units: usize,
    ) -> laravel::Result<()> {
        if items.is_empty() {
            return Ok(());
        }

        for item in &items {
            if item.output.cache_hit {
                if let Some(mut cached) = AiChunkCache::first_where(
                    AiChunkCache::user_id.eq(self.user_id)
                        & AiChunkCache::content_hash.eq(&item.output.content_hash)
                        & AiChunkCache::ai_provider.eq(prepared.ai_provider)
                        & AiChunkCache::model_name.eq(&prepared.model_name)
                        & AiChunkCache::generation_mode.eq(prepared.generation_mode),
                )
                .await?
                {
                    let _ = update!(cached { hit_count += 1 }).await;
                }
            } else {
                self.store_cached_chunk(
                    &item.output.content_hash,
                    prepared,
                    &item.output.material,
                    TokenUsage {
                        prompt_tokens: item.output.usage_prompt_tokens,
                        output_tokens: item.output.usage_output_tokens,
                    },
                )
                .await;
            }
        }

        let deck_id = self.deck_id;
        let now = laravel::now().timestamp();
        let generation_mode = prepared.generation_mode;
        let max_unit_pos = items.iter().map(|i| i.unit_position).max().unwrap_or(0);

        let completed_chunks = db::transaction(async |_| {
            let chunk_indices: Vec<i32> = items.iter().map(|i| i.persisted_chunk_idx).collect();

            if generation_mode.includes_flashcards() {
                Flashcard::query()
                    .filter(Flashcard::deck_id.eq(deck_id) & Flashcard::source_chunk_index.is_in(&chunk_indices))
                    .delete()
                    .await?;

                let mut seen_flashcards: Vec<(String, String)> = Flashcard::query()
                    .filter(Flashcard::deck_id.eq(deck_id))
                    .get()
                    .await?
                    .into_iter()
                    .map(|card| (card.front, card.back))
                    .collect();

                let mut flashcard_items = Vec::new();
                for item in &items {
                    for card in &item.output.material.flashcards {
                        if seen_flashcards.iter().any(|(existing_front, existing_back)| {
                            is_near_duplicate_flashcard(&card.front, &card.back, existing_front, existing_back)
                        }) {
                            continue;
                        }
                        seen_flashcards.push((card.front.clone(), card.back.clone()));
                        flashcard_items.push(NewFlashcardItem {
                            source_chunk_index: item.persisted_chunk_idx,
                            source_citation: item.source_citation.clone(),
                            front: card.front.clone(),
                            back: card.back.clone(),
                            hint: card.hint.clone(),
                            explanation: card.explanation.clone(),
                        });
                    }
                }
                deck_items::insert_flashcards(deck_id, &flashcard_items, now).await?;
            }

            if generation_mode.includes_quiz() {
                QuizQuestion::query()
                    .filter(QuizQuestion::deck_id.eq(deck_id) & QuizQuestion::source_chunk_index.is_in(&chunk_indices))
                    .delete()
                    .await?;

                let mut seen_questions: Vec<(QuizQuestionType, String, Vec<String>, String)> = QuizQuestion::query()
                    .filter(QuizQuestion::deck_id.eq(deck_id))
                    .get()
                    .await?
                    .into_iter()
                    .map(|q| {
                        let answer_text = quiz_question_correct_answer_text(&q);
                        (q.question_type, q.question, q.options.0, answer_text)
                    })
                    .collect();

                let mut quiz_items = Vec::new();
                for item in &items {
                    for question in &item.output.material.quiz_questions {
                        let cand_answer = generated_question_correct_answer_text(question);
                        let cand_sig = QuizSignatureInput {
                            question_type: question.question_type,
                            question: &question.question,
                            options: &question.options,
                            correct_answer_text: cand_answer.clone(),
                        };

                        if seen_questions.iter().any(|(q_type, q_text, q_opts, ans_text)| {
                            let existing_sig = QuizSignatureInput {
                                question_type: *q_type,
                                question: q_text,
                                options: q_opts,
                                correct_answer_text: ans_text.clone(),
                            };
                            is_near_duplicate_quiz_question(&cand_sig, &existing_sig)
                        }) {
                            continue;
                        }
                        seen_questions.push((
                            question.question_type,
                            question.question.clone(),
                            question.options.clone(),
                            cand_answer,
                        ));

                        let correct_indices: Vec<i16> =
                            question.correct_indices.iter().map(|&idx| i16::from(idx)).collect();
                        quiz_items.push(NewQuizQuestionItem {
                            source_chunk_index: item.persisted_chunk_idx,
                            source_citation: item.source_citation.clone(),
                            question_type: question.question_type,
                            question: question.question.clone(),
                            options: question.options.clone(),
                            correct_index: i16::from(question.correct_index),
                            correct_indices,
                            matching_pairs: question.matching_pairs.clone(),
                            accepted_answers: question.accepted_answers.clone(),
                            rationale: question.rationale.clone(),
                        });
                    }
                }
                deck_items::insert_quiz_questions(deck_id, &quiz_items, now).await?;
            }

            let mut deck = Deck::find_or_fail(deck_id).await?;
            let next_completed = (max_unit_pos as i32 + 1).max(deck.completed_chunks);

            update!(deck {
                completed_chunks: next_completed,
                error_message: None::<String>,
            })
            .await?;

            Ok::<i32, laravel::Error>(next_completed)
        })
        .await?;

        self.broadcast_progress(DeckStatus::Processing, completed_chunks, total_units as i32)
            .await;

        Ok(())
    }

    async fn finalize_deck(&self, total_chunks: i32) -> laravel::Result<()> {
        let mut deck = Deck::find_or_fail(self.deck_id).await?;

        update!(deck {
            status: DeckStatus::Ready,
            completed_chunks: total_chunks,
            error_message: None::<String>,
        })
        .await?;

        self.broadcast_progress(DeckStatus::Ready, total_chunks, total_chunks)
            .await;

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn run_with_slow_notice_after<F, T>(
        &self,
        threshold: std::time::Duration,
        deck_title: &str,
        unit_index: usize,
        total_units: usize,
        _ai_provider: AiProvider,
        _model: &str,
        fut: F,
    ) -> T
    where
        F: std::future::Future<Output = T>,
    {
        tokio::pin!(fut);
        let sleep = tokio::time::sleep(threshold);
        tokio::pin!(sleep);

        tokio::select! {
            output = &mut fut => output,
            _ = &mut sleep => {
                let unit_num = unit_index + 1;
                let title_label = deck_label(self.deck_id, deck_title);
                let message = format!(
                    "{title_label} (step {unit_num} of {total_units}) is taking longer than expected. High demand or large source material may slow generation.",
                );

                self.broadcast_notice(
                    deck_title,
                    DeckNoticeLevel::Warning,
                    "slow_generation",
                    "Deck generation is taking longer than usual",
                    &message,
                    false,
                )
                .await;

                fut.await
            }
        }
    }

    async fn broadcast_progress(&self, status: DeckStatus, completed_chunks: i32, total_chunks: i32) {
        let result = DeckGenerationProgressed {
            deck_id: self.deck_id,
            user_id: self.user_id,
            status,
            completed_chunks,
            total_chunks,
        }
        .dispatch()
        .await;

        if let Err(err) = result {
            tracing::warn!(
                deck_id = self.deck_id,
                error = %err,
                "Failed to broadcast deck generation progress"
            );
        }
    }

    async fn broadcast_notice(
        &self,
        deck_title: &str,
        level: DeckNoticeLevel,
        code: &str,
        title: &str,
        message: &str,
        retrying: bool,
    ) {
        let result = DeckGenerationNotified {
            deck_id: self.deck_id,
            user_id: self.user_id,
            deck_title: deck_title.to_owned(),
            level,
            code: code.to_owned(),
            title: title.to_owned(),
            message: message.to_owned(),
            retrying,
        }
        .dispatch()
        .await;

        if let Err(err) = result {
            tracing::warn!(
                deck_id = self.deck_id,
                code,
                error = %err,
                "Failed to broadcast deck generation notification"
            );
        }
    }

    async fn report_retry_warning(&self, deck_title: &str, code: &str, title: &str, message: &str) {
        self.record_retry_warning(message).await;
        self.broadcast_notice(deck_title, DeckNoticeLevel::Warning, code, title, message, true)
            .await;
    }

    async fn record_retry_warning(&self, message: &str) {
        if let Ok(Some(mut deck)) = Deck::find(self.deck_id).await
            && deck.status != DeckStatus::Failed
        {
            let trimmed: String = message.chars().take(500).collect();
            let _ = update!(deck {
                error_message: Some(trimmed),
            })
            .await;
        }
    }
}

fn provider_concurrency(provider: AiProvider) -> usize {
    match provider {
        AiProvider::GoogleAiStudio | AiProvider::OpenAiCompatible => 3,
        AiProvider::Ollama => 2,
    }
}

fn chunk_plan(ai_provider: AiProvider, profile: SourceProfile, is_slide_deck: bool) -> (usize, usize, Option<usize>) {
    match (ai_provider, profile) {
        (AiProvider::GoogleAiStudio | AiProvider::OpenAiCompatible, SourceProfile::QuizBank) => {
            (GEMINI_CHUNK_CHARS, GEMINI_OVERLAP_CHARS, None)
        }
        (AiProvider::Ollama, SourceProfile::QuizBank) => (DEFAULT_CHUNK_CHARS, DEFAULT_OVERLAP_CHARS, None),
        (
            AiProvider::GoogleAiStudio | AiProvider::OpenAiCompatible,
            SourceProfile::LectureDocument | SourceProfile::Mixed,
        ) => (
            GEMINI_LECTURE_CHUNK_CHARS,
            LECTURE_OVERLAP_CHARS,
            if is_slide_deck {
                Some(GEMINI_MAX_SECTIONS_PER_CHUNK)
            } else {
                None
            },
        ),
        (AiProvider::Ollama, SourceProfile::LectureDocument | SourceProfile::Mixed) => (
            OLLAMA_LECTURE_CHUNK_CHARS,
            LECTURE_OVERLAP_CHARS,
            if is_slide_deck {
                Some(OLLAMA_MAX_SECTIONS_PER_CHUNK)
            } else {
                None
            },
        ),
    }
}

fn deck_label(deck_id: u64, deck_title: &str) -> String {
    let trimmed = deck_title.trim();
    if trimmed.is_empty() {
        format!("Deck #{deck_id}")
    } else {
        format!("\"{trimmed}\"")
    }
}

fn classify_google_ai_retry_notice(
    deck_title: &str,
    err: &GoogleAiStudioError,
) -> (&'static str, &'static str, String) {
    let prefix = if deck_title.trim().is_empty() {
        "Study deck".to_owned()
    } else {
        format!("\"{}\"", deck_title.trim())
    };

    match err {
        GoogleAiStudioError::HighDemand { message, .. } => (
            "high_demand",
            "Model experiencing high demand",
            format!("{prefix}: {message} Retrying automatically…"),
        ),
        GoogleAiStudioError::RateLimited { message } => (
            "rate_limited",
            "API rate limit reached",
            format!("{prefix}: {message} Retrying automatically…"),
        ),
        GoogleAiStudioError::Timeout { model, .. } => (
            "timeout",
            "AI request timed out",
            format!("{prefix}: Google AI Studio timed out with `{model}`. Retrying automatically…"),
        ),
        GoogleAiStudioError::Unreachable { .. } => (
            "unreachable",
            "Cannot reach Google AI Studio",
            format!("{prefix}: Network connection to Google AI Studio failed. Retrying automatically…"),
        ),
        GoogleAiStudioError::HttpStatus { status, body } => (
            "api_error",
            "Google AI Studio error",
            format!("{prefix}: HTTP {status} ({body}). Retrying automatically…"),
        ),
        GoogleAiStudioError::MalformedJson { .. } | GoogleAiStudioError::InvalidContent { .. } => (
            "invalid_response",
            "AI returned an incomplete response",
            format!("{prefix}: {err} Retrying automatically…"),
        ),
        _ => (
            "api_error",
            "Google AI Studio error",
            format!("{prefix}: {err} Retrying automatically…"),
        ),
    }
}

fn classify_ollama_retry_notice(deck_title: &str, err: &OllamaError) -> (&'static str, &'static str, String) {
    let prefix = if deck_title.trim().is_empty() {
        "Study deck".to_owned()
    } else {
        format!("\"{}\"", deck_title.trim())
    };

    match err {
        OllamaError::Overloaded { message, .. } => (
            "high_demand",
            "Ollama model busy",
            format!("{prefix}: {message} Retrying automatically…"),
        ),
        OllamaError::Timeout { model, .. } => (
            "timeout",
            "AI request timed out",
            format!("{prefix}: Ollama timed out with `{model}`. Retrying automatically…"),
        ),
        OllamaError::Unreachable { .. } => (
            "unreachable",
            "Cannot reach Ollama",
            format!("{prefix}: Cannot reach local Ollama server. Retrying automatically…"),
        ),
        OllamaError::HttpStatus { status, body } => (
            "api_error",
            "Ollama API error",
            format!("{prefix}: HTTP {status} ({body}). Retrying automatically…"),
        ),
        OllamaError::MalformedJson { .. } | OllamaError::InvalidContent { .. } => (
            "invalid_response",
            "AI returned an incomplete response",
            format!("{prefix}: {err} Retrying automatically…"),
        ),
        _ => (
            "api_error",
            "Ollama error",
            format!("{prefix}: {err} Retrying automatically…"),
        ),
    }
}

fn classify_openai_retry_notice(deck_title: &str, err: &OpenAiCompatibleError) -> (&'static str, &'static str, String) {
    let prefix = if deck_title.trim().is_empty() {
        "Study deck".to_owned()
    } else {
        format!("\"{}\"", deck_title.trim())
    };

    match err {
        OpenAiCompatibleError::HighDemand { message, .. } => (
            "high_demand",
            "Model experiencing high demand",
            format!("{prefix}: {message} Retrying automatically…"),
        ),
        OpenAiCompatibleError::RateLimited { message } => (
            "rate_limited",
            "API rate limit reached",
            format!("{prefix}: {message} Retrying automatically…"),
        ),
        OpenAiCompatibleError::Timeout { model, .. } => (
            "timeout",
            "AI request timed out",
            format!("{prefix}: Provider timed out with `{model}`. Retrying automatically…"),
        ),
        OpenAiCompatibleError::Unreachable { .. } => (
            "unreachable",
            "Cannot reach OpenAI-compatible endpoint",
            format!("{prefix}: Network connection failed. Retrying automatically…"),
        ),
        OpenAiCompatibleError::HttpStatus { status, body } => (
            "api_error",
            "OpenAI-compatible API error",
            format!("{prefix}: HTTP {status} ({body}). Retrying automatically…"),
        ),
        OpenAiCompatibleError::MalformedJson { .. } | OpenAiCompatibleError::InvalidContent { .. } => (
            "invalid_response",
            "AI returned an incomplete response",
            format!("{prefix}: {err} Retrying automatically…"),
        ),
        _ => (
            "api_error",
            "OpenAI-compatible API error",
            format!("{prefix}: {err} Retrying automatically…"),
        ),
    }
}

fn classify_failure_message(message: &str) -> (&'static str, &'static str) {
    let lower = message.to_ascii_lowercase();
    if lower.contains("high demand")
        || lower.contains("overloaded")
        || lower.contains("503")
        || lower.contains("unavailable")
    {
        ("high_demand", "Model experiencing high demand")
    } else if lower.contains("rate limit") || lower.contains("quota") || lower.contains("429") {
        ("rate_limited", "API rate limit reached")
    } else if lower.contains("timed out") || lower.contains("timeout") {
        ("timeout", "AI request timed out")
    } else if lower.contains("api key") {
        ("invalid_api_key", "Invalid or missing API key")
    } else if lower.contains("cannot reach") || lower.contains("unreachable") {
        ("unreachable", "Unable to reach AI provider")
    } else if lower.contains("not available") || lower.contains("not installed") || lower.contains("not found") {
        ("model_not_found", "Model not available")
    } else {
        ("generation_failed", "Deck generation failed")
    }
}
