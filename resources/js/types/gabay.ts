export type UserRole = 'user' | 'admin';
export type AiProvider = 'ollama' | 'google_ai_studio' | 'openai_compatible';
export type GenerationMode = 'both' | 'flashcards_only' | 'quiz_only';
export type GenerationDifficulty = 'intro' | 'standard' | 'exam_hard';
export type GenerationDensity = 'light' | 'normal' | 'thorough';
export type SchedulerAlgorithm = 'sm2' | 'fsrs';
export type DeckStatus = 'pending' | 'processing' | 'ready' | 'failed';
export type ReviewRating = 'again' | 'hard' | 'good' | 'easy';
export type QuizQuestionType = 'single_choice' | 'multiple_select' | 'true_false' | 'matching' | 'short_answer';

export interface MatchingPair {
    left: string;
    right: string;
}

export interface AuthUser {
    id: number;
    name: string;
    email: string;
    role: UserRole;
    scheduler?: SchedulerAlgorithm;
    daily_new_limit?: number | null;
    daily_review_limit?: number | null;
}

export interface DeckTagBrief {
    id: number;
    name: string;
}

export interface TagSummary {
    id: number;
    name: string;
    decks_count: number;
}

export interface PublicTagSummary {
    name: string;
    normalized_name: string;
    decks_count: number;
}

export interface DeckAuthor {
    id: number;
    name: string;
    role: UserRole;
}

export interface DeckAbilities {
    update: boolean;
    delete: boolean;
    duplicate: boolean;
}

export interface Deck {
    id: number;
    user_id: number;
    user?: DeckAuthor | null;
    tag_id: number | null;
    tag?: { id: number; name: string } | null;
    tags?: DeckTagBrief[];
    title: string;
    description: string | null;
    is_public: boolean;
    archived_at: string | null;
    ai_provider: AiProvider;
    model_name: string;
    generation_mode: GenerationMode;
    difficulty?: GenerationDifficulty;
    density?: GenerationDensity;
    output_language?: string | null;
    custom_instructions?: string | null;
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
    user_id: number;
    author_name: string;
    author_role: UserRole;
    tag_id: number | null;
    tag_name: string | null;
    tags: DeckTagBrief[];
    title: string;
    description: string | null;
    is_public: boolean;
    is_bookmarked: boolean;
    archived_at: string | null;
    is_owner: boolean;
    can_edit: boolean;
    can_delete: boolean;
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
    archived_decks_count: number;
    total_due_cards: number;
    reviewed_today: number;
    public_decks_count: number;
}

export interface DashboardFilters {
    q: string;
    tag: string;
    visibility: string;
    archived: boolean;
}

export interface AnalyticsSummary {
    current_streak: number;
    longest_streak: number;
    total_reviews: number;
    reviews_30d: number;
    reviewed_today: number;
    retention_rate_all: number;
    retention_rate_30d: number;
    total_quizzes: number;
    average_quiz_score: number;
}

export interface DailyActivityPoint {
    date: string;
    count: number;
}

export interface DailyReviewBar {
    date: string;
    total: number;
    retained: number;
    again: number;
}

export interface QuizTrendPoint {
    id: number;
    deck_id: number;
    deck_title: string;
    total_questions: number;
    correct_count: number;
    score_percent: number;
    completed_at: string;
}

export interface LeechCard {
    flashcard_id: number;
    deck_id: number;
    deck_title: string;
    front: string;
    back: string;
    total_reviews: number;
    again_count: number;
    lapse_rate: number;
    last_reviewed_at: string | null;
}

export interface PaginationLink {
    url: string | null;
    label: string;
    page: number | null;
    active: boolean;
}

export interface PaginatedData<T> {
    data: T[];
    current_page: number;
    last_page: number;
    per_page: number;
    total: number;
    from: number | null;
    to: number | null;
    first_page_url: string;
    last_page_url: string;
    prev_page_url: string | null;
    next_page_url: string | null;
    path: string;
    links: PaginationLink[];
}

export interface AdminUserRow {
    id: number;
    name: string;
    email: string;
    role: UserRole;
    is_suspended: boolean;
    suspended_at: string | null;
    suspended_reason: string | null;
    email_verified: boolean;
    is_logged_in: boolean;
    is_online: boolean;
    active_sessions_count: number;
    last_login_at: string | null;
    last_active_at: string | null;
    last_login_ip: string | null;
    last_user_agent: string | null;
    login_count: number;
    decks_count: number;
    public_decks_count: number;
    reviews_count: number;
    quizzes_count: number;
    created_at: string;
}

export interface AdminOverviewStats {
    total_users: number;
    admin_count: number;
    suspended_users: number;
    logged_in_users: number;
    active_sessions_count: number;
    online_users: number;
    active_last_24h: number;
    total_decks: number;
    public_decks_count: number;
    audit_events_24h: number;
}

export interface AdminPasswordResetLinkResponse {
    user_id: number;
    user_name: string;
    user_email: string;
    reset_path: string;
    reset_url: string;
    expires_at: string;
}

export interface AdminUserFilters {
    q: string;
    role: string;
    status: string;
    sort: string;
}

export interface AdminUserSessionItem {
    session_hint: string;
    ip_address: string | null;
    user_agent: string | null;
    last_activity: string;
}

export interface AdminUserDetail {
    user: AdminUserRow;
    active_sessions: AdminUserSessionItem[];
    recent_audit_logs: AuditLogRow[];
}

export type AuditCategory = 'auth' | 'account' | 'admin' | 'moderation' | 'system';
export type AuditSeverity = 'info' | 'warning' | 'critical';

export interface AuditLogRow {
    id: number;
    actor_id: number | null;
    actor_name: string | null;
    actor_email: string | null;
    action: string;
    category: AuditCategory;
    severity: AuditSeverity;
    target_type: string | null;
    target_id: string | null;
    target_label: string | null;
    summary: string;
    metadata: Record<string, unknown> | null;
    ip_address: string | null;
    user_agent: string | null;
    created_at: string;
    updated_at: string;
}

export interface AuditLogStats {
    total_events: number;
    events_24h: number;
    failed_logins_24h: number;
    warning_and_critical_24h: number;
    admin_actions_7d: number;
}

export interface AuditLogFilters {
    q: string;
    category: string;
    severity: string;
    action: string;
    actor_id: number | null;
    range: string;
}

export interface AuditActorSummary {
    id: number;
    name: string;
    email: string;
}

export interface Flashcard {
    id: number;
    deck_id: number;
    deck_title?: string | null;
    source_chunk_index: number;
    source_citation?: string | null;
    front: string;
    back: string;
    hint: string | null;
    explanation: string | null;
    ease_factor: number;
    interval_days: number;
    repetitions: number;
    fsrs_stability?: number | null;
    fsrs_difficulty?: number | null;
    fsrs_lapses?: number;
    next_review_at: string;
    last_reviewed_at: string | null;
}

export interface PreviousCardState {
    ease_factor: number;
    interval_days: number;
    repetitions: number;
    fsrs_stability?: number | null;
    fsrs_difficulty?: number | null;
    fsrs_lapses?: number;
    next_review_at: string;
    last_reviewed_at: string | null;
    had_progress: boolean;
}

export interface ReviewResponse {
    review_log_id: number;
    flashcard_id: number;
    rating: ReviewRating;
    ease_factor: number;
    interval_days: number;
    repetitions: number;
    fsrs_stability?: number | null;
    fsrs_difficulty?: number | null;
    fsrs_lapses?: number;
    next_review_at: string;
    previous_state: PreviousCardState;
}

export interface QuizQuestion {
    id: number;
    deck_id: number;
    source_chunk_index: number;
    source_citation?: string | null;
    question_type: QuizQuestionType;
    question: string;
    options: string[];
    correct_index: number;
    correct_indices: number[];
    matching_pairs: MatchingPair[];
    accepted_answers?: string[];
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

export interface OpenAiModel {
    id: string;
    owned_by?: string;
}

export interface DailyLimitStatus {
    new_studied_today: number;
    new_limit: number | null;
    reviews_studied_today: number;
    review_limit: number | null;
    hidden_by_limit: number;
}

export interface TutorChatMessage {
    role: 'user' | 'assistant';
    content: string;
}

export interface ShortAnswerGradeResponse {
    is_correct: boolean;
    graded_by: 'local' | 'ai';
    feedback: string;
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

export interface ProviderProbeStatus {
    ollama_checked: boolean;
    connected: boolean;
    models: OllamaModel[];
    connection_error: string | null;
    google_checked: boolean;
    google_connected: boolean;
    google_models: GoogleAiModel[];
    google_connection_error: string | null;
    openai_checked?: boolean;
    openai_connected?: boolean;
    openai_models?: OpenAiModel[];
    openai_connection_error?: string | null;
}

export interface TokenCacheStats {
    explanation_entries: number;
    explanation_hits: number;
    chunk_entries: number;
    chunk_hits: number;
    estimated_tokens_saved: number;
}
