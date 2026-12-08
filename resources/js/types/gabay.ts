export type AiProvider = 'ollama' | 'google_ai_studio';
export type GenerationMode = 'both' | 'flashcards_only' | 'quiz_only';
export type DeckStatus = 'pending' | 'processing' | 'ready' | 'failed';
export type ReviewRating = 'again' | 'hard' | 'good' | 'easy';
export type QuizQuestionType = 'single_choice' | 'multiple_select' | 'true_false' | 'matching';

export interface MatchingPair {
    left: string;
    right: string;
}

export interface AuthUser {
    id: number;
    name: string;
    email: string;
}

export interface TagSummary {
    id: number;
    name: string;
    decks_count: number;
}

export interface Deck {
    id: number;
    user_id: number;
    tag_id: number | null;
    tag?: { id: number; name: string } | null;
    title: string;
    description: string | null;
    ai_provider: AiProvider;
    model_name: string;
    generation_mode: GenerationMode;
    status: DeckStatus;
    total_chunks: number;
    completed_chunks: number;
    error_message: string | null;
    workflow_run_id: string | null;
    created_at: string;
    updated_at: string;
}

export interface DeckSummary {
    id: number;
    tag_id: number | null;
    tag_name: string | null;
    title: string;
    description: string | null;
    ai_provider: AiProvider;
    model_name: string;
    status: DeckStatus;
    total_chunks: number;
    completed_chunks: number;
    error_message: string | null;
    total_cards: number;
    due_cards: number;
    quiz_count: number;
    updated_at: string;
}

export interface DashboardStats {
    total_decks: number;
    total_due_cards: number;
    reviewed_today: number;
}

export interface Flashcard {
    id: number;
    deck_id: number;
    source_chunk_index: number;
    front: string;
    back: string;
    hint: string | null;
    explanation: string | null;
    ease_factor: number;
    interval_days: number;
    repetitions: number;
    next_review_at: string;
    last_reviewed_at: string | null;
}

export interface QuizQuestion {
    id: number;
    deck_id: number;
    source_chunk_index: number;
    question_type: QuizQuestionType;
    question: string;
    options: string[];
    correct_index: number;
    correct_indices: number[];
    matching_pairs: MatchingPair[];
    rationale: string;
}

export interface QuizSessionLog {
    id: number;
    user_id: number;
    deck_id: number;
    total_questions: number;
    correct_count: number;
    wrong_count: number;
    score_percent: number;
    completed_at: string;
    created_at: string;
}

export interface OllamaModel {
    name: string;
    size: number;
    modified_at: string;
}

export interface GoogleAiModel {
    name: string;
    display_name: string;
    description: string;
    input_token_limit: number;
    output_token_limit: number;
}

export type DeckNoticeLevel = 'warning' | 'error';

export interface DeckGenerationNotice {
    deck_id: number;
    user_id: number;
    deck_title: string;
    level: DeckNoticeLevel;
    code: string;
    title: string;
    message: string;
    retrying: boolean;
}

export interface CreateProviderModels {
    provider: AiProvider;
    ollama_models: OllamaModel[];
    google_models: GoogleAiModel[];
    error: string | null;
}

export interface ProviderProbeStatus {
    ollama_checked: boolean;
    connected: boolean;
    models: OllamaModel[];
    connection_error: string | null;
    google_checked: boolean;
    google_connected: boolean;
    google_models: GoogleAiModel[];
    google_connection_error: string | null;
}

export interface TokenCacheStats {
    explanation_entries: number;
    explanation_hits: number;
    chunk_entries: number;
    chunk_hits: number;
    estimated_tokens_saved: number;
}
