use std::collections::HashSet;

use laravel::db;
use laravel::model::{row, update};
use laravel::prelude::*;
use laravel::queue::Queueable;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::workflow::{self, Run, workflow};
use serde::{Deserialize, Serialize};

use crate::actions::deck_items::{self, NewFlashcardItem, NewQuizQuestionItem};
use crate::events::{DeckGenerationNotified, DeckGenerationProgressed, DeckNoticeLevel};
use crate::models::{
    AiChunkCache, AiProvider, Deck, DeckStatus, Flashcard, GenerationMode, QuizQuestion, Source, SourceKind,
    UserSetting,
};
use crate::services::ai::{
    GeneratedChunkMaterial, ImageInput, TokenUsage, detect_image_mime_type, normalized_dedupe_key,
    photo_batch_cache_hash, text_chunk_cache_hash,
};
use crate::services::document_parser::{
    DEFAULT_CHUNK_CHARS, DEFAULT_OVERLAP_CHARS, DocumentParserService, GEMINI_CHUNK_CHARS, GEMINI_OVERLAP_CHARS,
    TextChunk,
};
use crate::services::google_ai_studio::{GoogleAiStudioError, GoogleAiStudioService};
use crate::services::ollama::{OllamaError, OllamaService};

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
struct PreparedGeneration {
    #[serde(default)]
    deck_title: String,
    ai_provider: AiProvider,
    ollama_base_url: String,
    model_name: String,
    #[serde(default)]
    generation_mode: GenerationMode,
    #[serde(default)]
    chunks: Vec<TextChunk>,
    #[serde(default)]
    photo_batches: Vec<PhotoBatch>,
    #[serde(default)]
    total_photos: usize,
}

#[derive(Queueable)]
pub struct GenerateStudyDeck {
    pub deck_id: u64,
    pub user_id: u64,
}

#[workflow(name = "decks.generate")]
impl GenerateStudyDeck {
    async fn handle(
        self,
        run: &Run,
        ollama: Inject<OllamaService>,
        google_ai: Inject<GoogleAiStudioService>,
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

        let total_units = if !prepared.photo_batches.is_empty() {
            prepared.photo_batches.len()
        } else {
            prepared.chunks.len()
        };

        run.set_attribute("total_chunks", total_units.to_string());
        run.set_attribute("ai_provider", prepared.ai_provider.label());
        run.set_attribute("generation_mode", prepared.generation_mode.as_str());
        run.set_attribute("phase", "generating");

        if !prepared.photo_batches.is_empty() {
            run.set_attribute("source_type", "photos");

            for batch in &prepared.photo_batches {
                let step_name = format!("process-photo-batch-{}", batch.index);

                run.step(
                    step_name,
                    self.generate_and_persist_photo_batch(&ollama, &google_ai, &prepared, batch, total_units),
                )
                .tries(3)
                .backoff([5.seconds(), 15.seconds()])
                .timeout(8.minutes())
                .await?;
            }
        } else {
            for chunk in &prepared.chunks {
                let step_name = format!("process-chunk-{}", chunk.index);

                run.step(
                    step_name,
                    self.generate_and_persist_chunk(&ollama, &google_ai, &prepared, chunk, total_units),
                )
                .tries(3)
                .backoff([5.seconds(), 15.seconds()])
                .timeout(7.minutes())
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
        let sources = Source::query()
            .filter(Source::deck_id.eq(deck.id))
            .order_by(Source::id.asc())
            .get()
            .await?;

        if sources.is_empty() {
            return Err(workflow::fatal(laravel::Error::msg("Deck has no study sources.")));
        }

        let settings = UserSetting::resolved_for_user(self.user_id).await?;
        let ai_provider = deck.ai_provider;
        let model_name = if deck.model_name.trim().is_empty() {
            settings.default_model_for(ai_provider).to_owned()
        } else {
            deck.model_name.clone()
        };

        if sources.iter().all(|s| s.kind == SourceKind::Image) {
            let mut photo_refs = Vec::with_capacity(sources.len());
            for (idx, source) in sources.iter().enumerate() {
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
                AiProvider::GoogleAiStudio => GEMINI_PHOTOS_PER_BATCH,
                AiProvider::Ollama => OLLAMA_PHOTOS_PER_BATCH,
            };
            let total_photos = photo_refs.len();
            let photo_batches: Vec<PhotoBatch> = photo_refs
                .chunks(batch_size)
                .enumerate()
                .map(|(batch_index, slice)| PhotoBatch {
                    index: batch_index,
                    photo_start_index: batch_index * batch_size,
                    photos: slice.to_vec(),
                })
                .collect();
            let total_batches = photo_batches.len() as i32;

            update!(deck {
                status: DeckStatus::Processing,
                total_chunks: total_batches,
                completed_chunks: 0,
                error_message: None::<String>,
            })
            .await?;

            self.broadcast_progress(DeckStatus::Processing, 0, total_batches).await;

            return Ok(PreparedGeneration {
                deck_title: deck.title,
                ai_provider,
                ollama_base_url: settings.ollama_base_url,
                model_name,
                generation_mode: deck.generation_mode,
                chunks: Vec::new(),
                photo_batches,
                total_photos,
            });
        }

        let mut source = sources.into_iter().next().expect("checked non-empty");
        let extracted = parser.extract_text(&source).await.map_err(workflow::fatal)?;

        let (chunk_chars, overlap_chars) = match ai_provider {
            AiProvider::GoogleAiStudio => (GEMINI_CHUNK_CHARS, GEMINI_OVERLAP_CHARS),
            AiProvider::Ollama => (DEFAULT_CHUNK_CHARS, DEFAULT_OVERLAP_CHARS),
        };
        let chunks = parser.chunk_normalized_text(&extracted, chunk_chars, overlap_chars);
        if chunks.is_empty() {
            return Err(workflow::fatal(laravel::Error::msg(
                "Source text produced zero study chunks.",
            )));
        }

        let char_count = extracted.chars().count() as i32;
        let total_chunks = chunks.len() as i32;

        db::transaction(async |_| {
            update!(source {
                extracted_text: Some(extracted.clone()),
                char_count,
            })
            .await?;

            update!(deck {
                status: DeckStatus::Processing,
                total_chunks,
                completed_chunks: 0,
                error_message: None::<String>,
            })
            .await?;

            Ok(())
        })
        .await?;

        self.broadcast_progress(DeckStatus::Processing, 0, total_chunks).await;

        Ok(PreparedGeneration {
            deck_title: deck.title,
            ai_provider,
            ollama_base_url: settings.ollama_base_url,
            model_name,
            generation_mode: deck.generation_mode,
            chunks,
            photo_batches: Vec::new(),
            total_photos: 0,
        })
    }

    async fn generate_and_persist_photo_batch(
        &self,
        ollama: &OllamaService,
        google_ai: &GoogleAiStudioService,
        prepared: &PreparedGeneration,
        batch: &PhotoBatch,
        total_batches: usize,
    ) -> laravel::Result<()> {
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

        let content_hash = photo_batch_cache_hash(&images);
        if let Some(cached) = self.find_cached_chunk(&content_hash, prepared).await? {
            return self
                .persist_generated_material(
                    batch.index as i32,
                    total_batches,
                    prepared.generation_mode,
                    &cached.payload.0,
                )
                .await;
        }

        let (generated, usage) = match prepared.ai_provider {
            AiProvider::Ollama => {
                let result = self
                    .run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        batch.index,
                        total_batches,
                        prepared.ai_provider,
                        &prepared.model_name,
                        ollama.generate_study_material_from_images_with_usage(
                            &prepared.ollama_base_url,
                            &prepared.model_name,
                            &images,
                            batch.photo_start_index,
                            prepared.total_photos,
                            batch.index,
                            total_batches,
                            prepared.generation_mode,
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
                let settings = UserSetting::resolved_for_user(self.user_id).await?;
                let Some(api_key) = settings.google_ai_api_key else {
                    return Err(workflow::fatal(GoogleAiStudioError::MissingApiKey));
                };

                let result = self
                    .run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        batch.index,
                        total_batches,
                        prepared.ai_provider,
                        &prepared.model_name,
                        google_ai.generate_study_material_from_images_with_usage(
                            &api_key,
                            &prepared.model_name,
                            &images,
                            batch.photo_start_index,
                            prepared.total_photos,
                            batch.index,
                            total_batches,
                            prepared.generation_mode,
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
        };

        self.store_cached_chunk(&content_hash, prepared, &generated, usage)
            .await;

        self.persist_generated_material(batch.index as i32, total_batches, prepared.generation_mode, &generated)
            .await
    }

    async fn generate_and_persist_chunk(
        &self,
        ollama: &OllamaService,
        google_ai: &GoogleAiStudioService,
        prepared: &PreparedGeneration,
        chunk: &TextChunk,
        total_chunks: usize,
    ) -> laravel::Result<()> {
        let content_hash = text_chunk_cache_hash(&chunk.content);
        if let Some(cached) = self.find_cached_chunk(&content_hash, prepared).await? {
            return self
                .persist_generated_material(
                    chunk.index as i32,
                    total_chunks,
                    prepared.generation_mode,
                    &cached.payload.0,
                )
                .await;
        }

        let (generated, usage) = match prepared.ai_provider {
            AiProvider::Ollama => {
                let result = self
                    .run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        chunk.index,
                        total_chunks,
                        prepared.ai_provider,
                        &prepared.model_name,
                        ollama.generate_study_material_with_usage(
                            &prepared.ollama_base_url,
                            &prepared.model_name,
                            &chunk.content,
                            chunk.index,
                            total_chunks,
                            prepared.generation_mode,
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
                let settings = UserSetting::resolved_for_user(self.user_id).await?;
                let Some(api_key) = settings.google_ai_api_key else {
                    return Err(workflow::fatal(GoogleAiStudioError::MissingApiKey));
                };

                let result = self
                    .run_with_slow_notice_after(
                        SLOW_GENERATION_NOTICE_AFTER,
                        &prepared.deck_title,
                        chunk.index,
                        total_chunks,
                        prepared.ai_provider,
                        &prepared.model_name,
                        google_ai.generate_study_material_with_usage(
                            &api_key,
                            &prepared.model_name,
                            &chunk.content,
                            chunk.index,
                            total_chunks,
                            prepared.generation_mode,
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
        };

        self.store_cached_chunk(&content_hash, prepared, &generated, usage)
            .await;

        self.persist_generated_material(chunk.index as i32, total_chunks, prepared.generation_mode, &generated)
            .await
    }

    async fn find_cached_chunk(
        &self,
        content_hash: &str,
        prepared: &PreparedGeneration,
    ) -> laravel::Result<Option<AiChunkCache>> {
        let Some(mut cached) = AiChunkCache::first_where(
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

        update!(cached { hit_count += 1 }).await?;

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

    async fn persist_generated_material(
        &self,
        chunk_idx: i32,
        total_chunks: usize,
        generation_mode: GenerationMode,
        generated: &GeneratedChunkMaterial,
    ) -> laravel::Result<()> {
        let deck_id = self.deck_id;
        let now = laravel::now().timestamp();

        let completed_chunks = db::transaction(async |_| {
            Flashcard::query()
                .filter(Flashcard::deck_id.eq(deck_id) & Flashcard::source_chunk_index.eq(chunk_idx))
                .delete()
                .await?;

            QuizQuestion::query()
                .filter(QuizQuestion::deck_id.eq(deck_id) & QuizQuestion::source_chunk_index.eq(chunk_idx))
                .delete()
                .await?;

            if generation_mode.includes_flashcards() {
                let mut seen_flashcards: HashSet<String> = Flashcard::query()
                    .filter(Flashcard::deck_id.eq(deck_id))
                    .pluck(Flashcard::front)
                    .await?
                    .into_iter()
                    .map(|front| normalized_dedupe_key(&front))
                    .collect();

                let mut flashcard_items = Vec::with_capacity(generated.flashcards.len());
                for card in &generated.flashcards {
                    if !seen_flashcards.insert(normalized_dedupe_key(&card.front)) {
                        continue;
                    }
                    flashcard_items.push(NewFlashcardItem {
                        source_chunk_index: chunk_idx,
                        front: card.front.clone(),
                        back: card.back.clone(),
                        hint: card.hint.clone(),
                        explanation: card.explanation.clone(),
                    });
                }
                deck_items::insert_flashcards(deck_id, &flashcard_items, now).await?;
            }

            if generation_mode.includes_quiz() {
                let mut seen_questions: HashSet<String> = QuizQuestion::query()
                    .filter(QuizQuestion::deck_id.eq(deck_id))
                    .pluck(QuizQuestion::question)
                    .await?
                    .into_iter()
                    .map(|question| normalized_dedupe_key(&question))
                    .collect();

                let mut quiz_items = Vec::with_capacity(generated.quiz_questions.len());
                for question in &generated.quiz_questions {
                    if !seen_questions.insert(normalized_dedupe_key(&question.question)) {
                        continue;
                    }
                    let correct_indices: Vec<i16> =
                        question.correct_indices.iter().map(|&idx| i16::from(idx)).collect();
                    quiz_items.push(NewQuizQuestionItem {
                        source_chunk_index: chunk_idx,
                        question_type: question.question_type,
                        question: question.question.clone(),
                        options: question.options.clone(),
                        correct_index: i16::from(question.correct_index),
                        correct_indices,
                        matching_pairs: question.matching_pairs.clone(),
                        rationale: question.rationale.clone(),
                    });
                }
                deck_items::insert_quiz_questions(deck_id, &quiz_items, now).await?;
            }

            let mut deck = Deck::find_or_fail(deck_id).await?;
            let next_completed = (chunk_idx + 1).max(deck.completed_chunks);

            update!(deck {
                completed_chunks: next_completed,
                error_message: None::<String>,
            })
            .await?;

            Ok::<i32, laravel::Error>(next_completed)
        })
        .await?;

        self.broadcast_progress(DeckStatus::Processing, completed_chunks, total_chunks as i32)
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
        ai_provider: AiProvider,
        model: &str,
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
                    "{title_label} (step {unit_num} of {total_units}) is taking longer than expected with {} ({model}). High model demand or large source material may slow generation.",
                    ai_provider.label()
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
