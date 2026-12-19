<script setup lang="ts">
import { Head, Link } from '@inertiajs/vue3';
import {
    ArrowLeft,
    ArrowLeftRight,
    ArrowRight,
    CheckCircle2,
    HelpCircle,
    MessageSquare,
    Moon,
    RefreshCw,
    RotateCw,
    Send,
    Shuffle,
    Sparkles,
    Star,
    Sun,
    Undo2,
    Volume2,
    VolumeX,
    WifiOff,
} from '@/components/icons';
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import MarkdownContent from '@/components/MarkdownContent.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Kbd } from '@/components/ui/kbd';
import { Progress } from '@/components/ui/progress';
import { ScrollArea } from '@/components/ui/scroll-area';
import { Separator } from '@/components/ui/separator';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { useSwipeNavigation } from '@/composables/useSwipeNavigation';
import { useTheme } from '@/composables/useTheme';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readBroadcastCsrfHeaders, readXsrfToken } from '@/lib/csrf';
import {
    countOfflineReviews,
    enqueueOfflineReview,
    isLikelyNetworkError,
    removeOfflineReview,
    replayOfflineReviews,
} from '@/lib/offlineReviewQueue';
import { previewCardSchedule } from '@/lib/spacedRepetition';
import type {
    DailyLimitStatus,
    Deck,
    Flashcard,
    PreviousCardState,
    ReviewRating,
    ReviewResponse,
    SchedulerAlgorithm,
    TutorChatMessage,
} from '@/types/gabay';

const props = defineProps<{
    deck: Deck | null;
    session_title?: string;
    study_mode?: 'due' | 'all' | 'hard' | 'starred';
    cards: Flashcard[];
    starred_flashcard_ids?: number[];
    total_cards: number;
    practice_all: boolean;
    scheduler?: SchedulerAlgorithm;
    daily_limits?: DailyLimitStatus | null;
}>();

const activeScheduler = computed<SchedulerAlgorithm>(() => props.scheduler ?? 'sm2');

const backHref = computed(() => (props.deck ? `/decks/${props.deck.id}` : '/dashboard'));
const backLabel = computed(() => (props.deck ? 'Deck' : 'Dashboard'));
const headerTitle = computed(() => props.session_title ?? props.deck?.title ?? 'All Due Cards');
const modeBadgeLabel = computed(() => {
    if (props.study_mode === 'hard') return 'Hard & Lapsed';
    if (props.study_mode === 'starred') return 'Starred Only';
    if (props.practice_all) return 'Practice All';
    return 'Spaced Repetition';
});

const starredIds = ref<Set<number>>(new Set(props.starred_flashcard_ids ?? []));
const togglingStarId = ref<number | null>(null);

const { theme, toggleTheme } = useTheme();
const { notifyApiError, toastSuccess } = useToast();

const isOnline = ref(typeof navigator === 'undefined' ? true : navigator.onLine);
const pendingSyncCount = ref(0);
const isSyncingOffline = ref(false);

interface StudyEntry {
    uid: number;
    card: Flashcard;
    rated: ReviewRating | null;
}

const RATING_LABELS: Record<ReviewRating, string> = {
    again: 'Again',
    hard: 'Hard',
    good: 'Good',
    easy: 'Easy',
};

function ratingBadgeVariant(rating: ReviewRating): 'destructive' | 'warning' | 'success' | 'secondary' {
    switch (rating) {
        case 'again':
            return 'destructive';
        case 'hard':
            return 'warning';
        case 'good':
            return 'success';
        case 'easy':
            return 'secondary';
    }
}

const entries = ref<StudyEntry[]>(
    props.cards.map((card, index) => ({
        uid: index + 1,
        card,
        rated: null,
    })),
);
let nextEntryUid = props.cards.length + 1;
const currentIndex = ref(0);
const isFinished = ref(props.cards.length === 0);
const transitionDirection = ref<'forward' | 'backward'>('forward');

const isFlipped = ref(false);
const showHint = ref(false);
const isReversed = ref(false);
const isSubmitting = ref(false);
const isUndoing = ref(false);
const submitError = ref<string | null>(null);
const isSpeaking = ref(false);

const speechSupported = computed(
    () =>
        typeof window !== 'undefined' && 'speechSynthesis' in window && typeof SpeechSynthesisUtterance !== 'undefined',
);

interface ReviewUndoSnapshot {
    entryUid: number;
    requeuedUid: number | null;
    flashcardId: number;
    reviewLogId: number | null;
    offlineQueueId: string | null;
    rating: ReviewRating;
    previousState: PreviousCardState;
}

const lastReviewUndo = ref<ReviewUndoSnapshot | null>(null);

const sessionCounts = ref<Record<ReviewRating, number>>({
    again: 0,
    hard: 0,
    good: 0,
    easy: 0,
});

const completedCount = ref(0);
const initialCount = props.cards.length;
let reviewController: AbortController | null = null;
let cardTutorController: AbortController | null = null;

const tutorOpen = ref(false);
const tutorHistoryByCard = ref<Record<number, TutorChatMessage[]>>({});
const tutorDraft = ref('');
const tutorStreaming = ref(false);
const tutorError = ref<string | null>(null);
const tutorQuickPrompts = ['Explain simpler', 'Give a concrete example', 'How does this show up on exams?'];

const currentEntry = computed(() => entries.value[currentIndex.value] ?? null);
const currentCard = computed(() => currentEntry.value?.card ?? null);
const isCurrentStarred = computed(() => (currentCard.value ? starredIds.value.has(currentCard.value.id) : false));

async function toggleCurrentStar(): Promise<void> {
    const card = currentCard.value;
    if (!card || togglingStarId.value === card.id) return;

    const wasStarred = starredIds.value.has(card.id);
    const next = new Set(starredIds.value);
    if (wasStarred) next.delete(card.id);
    else next.add(card.id);
    starredIds.value = next;
    togglingStarId.value = card.id;

    try {
        const response = await fetch(`/flashcards/${card.id}/star`, {
            method: wasStarred ? 'DELETE' : 'POST',
            headers: {
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
        });
        if (!response.ok) {
            throw new Error(await extractResponseErrorMessage(response, 'Could not update star.'));
        }
    } catch (err) {
        const reverted = new Set(starredIds.value);
        if (wasStarred) reverted.add(card.id);
        else reverted.delete(card.id);
        starredIds.value = reverted;
        notifyApiError(parseUnknownErrorMessage(err, 'Could not update star.'), {
            fallbackTitle: 'Star update failed',
        });
    } finally {
        togglingStarId.value = null;
    }
}
const promptText = computed(() => {
    if (!currentCard.value) return '';
    return isReversed.value ? currentCard.value.back : currentCard.value.front;
});
const answerText = computed(() => {
    if (!currentCard.value) return '';
    return isReversed.value ? currentCard.value.front : currentCard.value.back;
});
const ratingPreviews = computed<Record<ReviewRating, string>>(() => {
    const card = currentCard.value;
    if (!card) {
        return { again: '10m', hard: '1d', good: '1d', easy: '4d' };
    }
    const sched = activeScheduler.value;
    return {
        again: previewCardSchedule(card, 'again', sched).label,
        hard: previewCardSchedule(card, 'hard', sched).label,
        good: previewCardSchedule(card, 'good', sched).label,
        easy: previewCardSchedule(card, 'easy', sched).label,
    };
});
const isCurrentRated = computed(() => currentEntry.value?.rated !== null);
const remainingUnratedCount = computed(() => entries.value.filter((entry) => entry.rated === null).length);
const canGoPrev = computed(() => !isFinished.value && currentIndex.value > 0);
const canGoNext = computed(() => !isFinished.value && currentIndex.value + 1 < entries.value.length);

const nextUnratedIndex = computed(() => {
    const ahead = entries.value.findIndex((entry, idx) => idx > currentIndex.value && entry.rated === null);
    if (ahead !== -1) {
        return ahead;
    }
    return entries.value.findIndex((entry) => entry.rated === null);
});

const cardTransitionName = computed(() => (transitionDirection.value === 'backward' ? 'card-swap-prev' : 'card-swap'));

const progressPercent = computed(() => {
    if (initialCount === 0) return 100;
    return Math.min(100, Math.round((completedCount.value / initialCount) * 100));
});

const {
    targetRef: swipeTarget,
    isDragging,
    swipeIntent,
    isBlockedIntent,
    willCommit,
    dragStyle,
    resetDrag,
    wasRecentSwipe,
} = useSwipeNavigation({
    canPrev: canGoPrev,
    canNext: canGoNext,
    disabled: () => isSubmitting.value || isFinished.value,
    onPrev: () => goToPrevCard(true),
    onNext: () => goToNextCard(true),
    rotationFactor: 0.014,
});

function stopSpeech(): void {
    if (speechSupported.value) {
        window.speechSynthesis.cancel();
    }
    isSpeaking.value = false;
}

function speakActiveFace(): void {
    if (!speechSupported.value || !currentCard.value) return;
    if (isSpeaking.value) {
        stopSpeech();
        return;
    }

    const text = (isFlipped.value ? answerText.value : promptText.value).replace(/[$`*_#]/g, ' ').trim();
    if (!text) return;

    window.speechSynthesis.cancel();
    const utterance = new SpeechSynthesisUtterance(text);
    utterance.onend = () => {
        isSpeaking.value = false;
    };
    utterance.onerror = () => {
        isSpeaking.value = false;
    };
    isSpeaking.value = true;
    window.speechSynthesis.speak(utterance);
}

function toggleReverseMode(): void {
    stopSpeech();
    isReversed.value = !isReversed.value;
    isFlipped.value = false;
    showHint.value = false;
}

function shuffleRemainingCards(): void {
    if (isSubmitting.value || isUndoing.value || isFinished.value) return;
    stopSpeech();
    const unrated = entries.value.filter((entry) => entry.rated === null);
    if (unrated.length < 2) return;

    const rated = entries.value.filter((entry) => entry.rated !== null);
    for (let i = unrated.length - 1; i > 0; i -= 1) {
        const j = Math.floor(Math.random() * (i + 1));
        [unrated[i], unrated[j]] = [unrated[j], unrated[i]];
    }

    entries.value = [...rated, ...unrated];
    currentIndex.value = rated.length;
    isFlipped.value = false;
    showHint.value = false;
    resetDrag();
}

function flipCard(): void {
    if (!currentCard.value || isSubmitting.value || isUndoing.value) return;
    stopSpeech();
    isFlipped.value = !isFlipped.value;
}

function handleCardClick(): void {
    if (wasRecentSwipe()) return;
    flipCard();
}

function resetCardTutor(): void {
    cardTutorController?.abort();
    cardTutorController = null;
    tutorStreaming.value = false;
    tutorError.value = null;
}

function openCardTutor(): void {
    if (!currentCard.value) return;
    tutorError.value = null;
    tutorOpen.value = true;
}

function handleTutorSheetChange(open: boolean): void {
    tutorOpen.value = open;
    if (!open) {
        resetCardTutor();
    }
}

const currentCardTutorMessages = computed<TutorChatMessage[]>(() => {
    if (!currentCard.value) return [];
    return tutorHistoryByCard.value[currentCard.value.id] ?? [];
});

async function sendCardTutorMessage(promptText?: string): Promise<void> {
    const card = currentCard.value;
    if (!card || tutorStreaming.value) return;

    const text = (promptText ?? tutorDraft.value).trim();
    if (!text) return;

    if (!promptText) {
        tutorDraft.value = '';
    }

    const existing = tutorHistoryByCard.value[card.id] ?? [];
    const priorHistory = existing.filter((msg) => msg.content.trim().length > 0).slice(-12);

    tutorError.value = null;
    cardTutorController?.abort();
    const controller = new AbortController();
    cardTutorController = controller;
    tutorStreaming.value = true;

    const nextMessages: TutorChatMessage[] = [
        ...existing,
        { role: 'user', content: text },
        { role: 'assistant', content: '' },
    ];
    tutorHistoryByCard.value = {
        ...tutorHistoryByCard.value,
        [card.id]: nextMessages,
    };
    const assistantIndex = nextMessages.length - 1;

    try {
        const res = await fetch(`/flashcards/${card.id}/tutor`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json, text/markdown, text/plain',
                'X-Requested-With': 'XMLHttpRequest',
                ...readBroadcastCsrfHeaders(),
            },
            signal: controller.signal,
            body: JSON.stringify({
                history: priorHistory,
                message: text,
            }),
        });

        if (!res.ok) {
            throw new Error(await extractResponseErrorMessage(res, 'Could not reach AI card tutor.'));
        }

        const reader = res.body?.getReader();
        if (!reader) {
            const fullText = await res.text();
            const list = [...(tutorHistoryByCard.value[card.id] ?? [])];
            if (list[assistantIndex]) {
                list[assistantIndex] = { role: 'assistant', content: fullText };
                tutorHistoryByCard.value = { ...tutorHistoryByCard.value, [card.id]: list };
            }
            return;
        }

        const decoder = new TextDecoder();
        let accumulated = '';
        while (true) {
            const { done, value } = await reader.read();
            if (done) break;
            if (controller.signal.aborted) return;
            accumulated += decoder.decode(value, { stream: true });
            const list = [...(tutorHistoryByCard.value[card.id] ?? [])];
            if (list[assistantIndex]) {
                list[assistantIndex] = { role: 'assistant', content: accumulated };
                tutorHistoryByCard.value = { ...tutorHistoryByCard.value, [card.id]: list };
            }
        }
        accumulated += decoder.decode();
        if (accumulated.length > 0) {
            const list = [...(tutorHistoryByCard.value[card.id] ?? [])];
            if (list[assistantIndex]) {
                list[assistantIndex] = { role: 'assistant', content: accumulated };
                tutorHistoryByCard.value = { ...tutorHistoryByCard.value, [card.id]: list };
            }
        }
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') return;
        const message = parseUnknownErrorMessage(err, 'Could not get AI tutor reply.');
        tutorError.value = message;
        const list = [...(tutorHistoryByCard.value[card.id] ?? [])];
        if (list[assistantIndex]?.content.trim() === '') {
            list.splice(assistantIndex, 1);
            tutorHistoryByCard.value = { ...tutorHistoryByCard.value, [card.id]: list };
        }
        notifyApiError(message, {
            fallbackTitle: 'Card tutor failed',
            key: 'study-card-tutor',
        });
    } finally {
        if (cardTutorController === controller) {
            cardTutorController = null;
            tutorStreaming.value = false;
        }
    }
}

function goToPrevCard(fromSwipe = false): void {
    if (!canGoPrev.value || isSubmitting.value || isUndoing.value) return;
    stopSpeech();
    resetCardTutor();
    if (!fromSwipe) {
        resetDrag();
    }
    transitionDirection.value = 'backward';
    currentIndex.value -= 1;
    isFlipped.value = false;
    showHint.value = false;
    submitError.value = null;
}

function goToNextCard(fromSwipe = false): void {
    if (!canGoNext.value || isSubmitting.value || isUndoing.value) return;
    stopSpeech();
    resetCardTutor();
    if (!fromSwipe) {
        resetDrag();
    }
    transitionDirection.value = 'forward';
    currentIndex.value += 1;
    isFlipped.value = false;
    showHint.value = false;
    submitError.value = null;
}

function jumpToNextUnrated(): void {
    if (isSubmitting.value || isUndoing.value) return;
    const targetIdx = nextUnratedIndex.value;
    if (targetIdx === -1 || targetIdx === currentIndex.value) return;
    stopSpeech();
    resetCardTutor();
    resetDrag();
    transitionDirection.value = targetIdx < currentIndex.value ? 'backward' : 'forward';
    currentIndex.value = targetIdx;
    isFlipped.value = false;
    showHint.value = false;
    submitError.value = null;
}

async function refreshPendingSyncCount(): Promise<void> {
    pendingSyncCount.value = await countOfflineReviews();
}

async function syncPendingReviews(): Promise<void> {
    if (isSyncingOffline.value || !isOnline.value) return;
    isSyncingOffline.value = true;
    try {
        const outcome = await replayOfflineReviews(async (record) => {
            const res = await fetch(`/flashcards/${record.flashcardId}/reviews`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                    'X-XSRF-TOKEN': readXsrfToken(),
                },
                body: JSON.stringify({ rating: record.rating }),
            });
            return { status: res.status, ok: res.ok };
        });
        await refreshPendingSyncCount();
        if (outcome.syncedCount > 0) {
            toastSuccess(`Synced ${outcome.syncedCount} offline review${outcome.syncedCount === 1 ? '' : 's'}.`);
        }
    } finally {
        isSyncingOffline.value = false;
    }
}

function applyRatedEntryTransition(
    entry: StudyEntry,
    rating: ReviewRating,
    updatedCard: Flashcard,
    previousState: PreviousCardState,
    ids: { reviewLogId: number | null; offlineQueueId: string | null },
): void {
    entry.card = updatedCard;
    entry.rated = rating;
    sessionCounts.value[rating] += 1;

    let requeuedUid: number | null = null;
    if (rating === 'again') {
        let unratedSeen = 0;
        let insertAt = entries.value.length;
        for (let idx = currentIndex.value + 1; idx < entries.value.length; idx += 1) {
            if (entries.value[idx].rated === null) {
                unratedSeen += 1;
                if (unratedSeen === 2) {
                    insertAt = idx + 1;
                    break;
                }
            }
        }
        requeuedUid = nextEntryUid++;
        entries.value.splice(insertAt, 0, {
            uid: requeuedUid,
            card: updatedCard,
            rated: null,
        });
    } else {
        completedCount.value += 1;
    }

    lastReviewUndo.value = {
        entryUid: entry.uid,
        requeuedUid,
        flashcardId: entry.card.id,
        reviewLogId: ids.reviewLogId,
        offlineQueueId: ids.offlineQueueId,
        rating,
        previousState,
    };

    const nextAhead = entries.value.findIndex((item, idx) => idx > currentIndex.value && item.rated === null);
    if (nextAhead !== -1) {
        transitionDirection.value = 'forward';
        currentIndex.value = nextAhead;
    } else {
        const earliestUnrated = entries.value.findIndex((item) => item.rated === null);
        if (earliestUnrated !== -1) {
            transitionDirection.value = earliestUnrated < currentIndex.value ? 'backward' : 'forward';
            currentIndex.value = earliestUnrated;
        } else {
            isFinished.value = true;
        }
    }

    isFlipped.value = false;
    showHint.value = false;
    resetDrag();
}

async function queueReviewOffline(entry: StudyEntry, rating: ReviewRating): Promise<void> {
    const preview = previewCardSchedule(entry.card, rating, activeScheduler.value);
    const nowIso = new Date().toISOString();
    const nextMs = preview.requeueMinutes
        ? Date.now() + preview.requeueMinutes * 60_000
        : Date.now() + preview.intervalDays * 86_400_000;

    const previousState: PreviousCardState = {
        ease_factor: entry.card.ease_factor,
        interval_days: entry.card.interval_days,
        repetitions: entry.card.repetitions,
        fsrs_stability: entry.card.fsrs_stability ?? 0,
        fsrs_difficulty: entry.card.fsrs_difficulty ?? 0,
        fsrs_lapses: entry.card.fsrs_lapses ?? 0,
        next_review_at: entry.card.next_review_at,
        last_reviewed_at: entry.card.last_reviewed_at,
        had_progress: entry.card.last_reviewed_at !== null,
    };

    const queued = await enqueueOfflineReview({
        flashcardId: entry.card.id,
        deckId: entry.card.deck_id,
        rating,
        queuedAt: nowIso,
    });
    await refreshPendingSyncCount();

    const updatedCard: Flashcard = {
        ...entry.card,
        ease_factor: preview.easeFactor,
        interval_days: preview.intervalDays,
        repetitions: preview.repetitions,
        fsrs_stability: preview.fsrsStability ?? entry.card.fsrs_stability,
        fsrs_difficulty: preview.fsrsDifficulty ?? entry.card.fsrs_difficulty,
        fsrs_lapses: preview.fsrsLapses,
        next_review_at: new Date(nextMs).toISOString(),
        last_reviewed_at: nowIso,
    };

    applyRatedEntryTransition(entry, rating, updatedCard, previousState, {
        reviewLogId: null,
        offlineQueueId: queued.id,
    });
}

async function rateCard(rating: ReviewRating): Promise<void> {
    const entry = currentEntry.value;
    if (!entry || entry.rated !== null || !isFlipped.value || isSubmitting.value || isUndoing.value) return;

    stopSpeech();
    reviewController?.abort();
    const controller = new AbortController();
    reviewController = controller;
    isSubmitting.value = true;
    submitError.value = null;

    try {
        if (!isOnline.value) {
            await queueReviewOffline(entry, rating);
            return;
        }

        const res = await fetch(`/flashcards/${entry.card.id}/reviews`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
            signal: controller.signal,
            body: JSON.stringify({ rating }),
        });

        if (!res.ok) {
            throw new Error(await extractResponseErrorMessage(res, 'Could not save review'));
        }

        const updated = (await res.json()) as ReviewResponse;

        if (controller.signal.aborted) {
            return;
        }

        const updatedCard: Flashcard = {
            ...entry.card,
            ease_factor: updated.ease_factor,
            interval_days: updated.interval_days,
            repetitions: updated.repetitions,
            fsrs_stability: updated.fsrs_stability ?? entry.card.fsrs_stability,
            fsrs_difficulty: updated.fsrs_difficulty ?? entry.card.fsrs_difficulty,
            fsrs_lapses: updated.fsrs_lapses ?? entry.card.fsrs_lapses,
            next_review_at: updated.next_review_at,
            last_reviewed_at: new Date().toISOString(),
        };

        applyRatedEntryTransition(entry, rating, updatedCard, updated.previous_state, {
            reviewLogId: updated.review_log_id,
            offlineQueueId: null,
        });
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') {
            return;
        }
        if (isLikelyNetworkError(err)) {
            isOnline.value = false;
            await queueReviewOffline(entry, rating);
            return;
        }
        const message = parseUnknownErrorMessage(err, 'Failed to save review.');
        submitError.value = message;
        notifyApiError(message, {
            fallbackTitle: 'Could not save review',
            key: 'study-save-review',
        });
    } finally {
        if (reviewController === controller) {
            reviewController = null;
            isSubmitting.value = false;
        }
    }
}

async function undoLastReview(): Promise<void> {
    const snapshot = lastReviewUndo.value;
    if (!snapshot || isSubmitting.value || isUndoing.value) return;

    stopSpeech();
    isUndoing.value = true;
    submitError.value = null;

    try {
        let restored: {
            ease_factor: number;
            interval_days: number;
            repetitions: number;
            fsrs_stability?: number | null;
            fsrs_difficulty?: number | null;
            fsrs_lapses?: number;
            next_review_at: string;
            last_reviewed_at: string | null;
        };

        if (snapshot.offlineQueueId) {
            await removeOfflineReview(snapshot.offlineQueueId);
            await refreshPendingSyncCount();
            restored = {
                ease_factor: snapshot.previousState.ease_factor,
                interval_days: snapshot.previousState.interval_days,
                repetitions: snapshot.previousState.repetitions,
                fsrs_stability: snapshot.previousState.fsrs_stability ?? 0,
                fsrs_difficulty: snapshot.previousState.fsrs_difficulty ?? 0,
                fsrs_lapses: snapshot.previousState.fsrs_lapses ?? 0,
                next_review_at: snapshot.previousState.next_review_at,
                last_reviewed_at: snapshot.previousState.last_reviewed_at,
            };
        } else {
            const res = await fetch(`/flashcards/${snapshot.flashcardId}/reviews/undo`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                    'X-XSRF-TOKEN': readXsrfToken(),
                },
                body: JSON.stringify({
                    review_log_id: snapshot.reviewLogId,
                    previous_ease_factor: snapshot.previousState.ease_factor,
                    previous_interval_days: snapshot.previousState.interval_days,
                    previous_repetitions: snapshot.previousState.repetitions,
                    previous_fsrs_stability: snapshot.previousState.fsrs_stability ?? 0,
                    previous_fsrs_difficulty: snapshot.previousState.fsrs_difficulty ?? 0,
                    previous_fsrs_lapses: snapshot.previousState.fsrs_lapses ?? 0,
                    previous_next_review_at: snapshot.previousState.next_review_at,
                    previous_last_reviewed_at: snapshot.previousState.last_reviewed_at,
                    had_progress: snapshot.previousState.had_progress,
                }),
            });

            if (!res.ok) {
                throw new Error(await extractResponseErrorMessage(res, 'Could not undo review'));
            }

            restored = (await res.json()) as typeof restored;
        }

        if (snapshot.requeuedUid !== null) {
            const requeuedIdx = entries.value.findIndex((item) => item.uid === snapshot.requeuedUid);
            if (requeuedIdx !== -1) {
                entries.value.splice(requeuedIdx, 1);
            }
        } else {
            completedCount.value = Math.max(0, completedCount.value - 1);
        }

        sessionCounts.value[snapshot.rating] = Math.max(0, sessionCounts.value[snapshot.rating] - 1);

        const targetIdx = entries.value.findIndex((item) => item.uid === snapshot.entryUid);
        if (targetIdx !== -1) {
            const target = entries.value[targetIdx];
            target.rated = null;
            target.card = {
                ...target.card,
                ease_factor: restored.ease_factor,
                interval_days: restored.interval_days,
                repetitions: restored.repetitions,
                fsrs_stability: restored.fsrs_stability ?? target.card.fsrs_stability,
                fsrs_difficulty: restored.fsrs_difficulty ?? target.card.fsrs_difficulty,
                fsrs_lapses: restored.fsrs_lapses ?? target.card.fsrs_lapses,
                next_review_at: restored.next_review_at,
                last_reviewed_at: restored.last_reviewed_at,
            };
            transitionDirection.value = targetIdx < currentIndex.value ? 'backward' : 'forward';
            currentIndex.value = targetIdx;
        }

        lastReviewUndo.value = null;
        isFinished.value = false;
        isFlipped.value = false;
        showHint.value = false;
        resetDrag();
    } catch (err) {
        const message = parseUnknownErrorMessage(err, 'Failed to undo review.');
        submitError.value = message;
        notifyApiError(message, {
            fallbackTitle: 'Could not undo review',
            key: 'study-undo-review',
        });
    } finally {
        isUndoing.value = false;
    }
}

function handleKeydown(event: KeyboardEvent): void {
    if (tutorOpen.value) return;
    const tag = (event.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;

    if (
        event.key.toLowerCase() === 'z' &&
        (event.metaKey || event.ctrlKey || !event.shiftKey) &&
        lastReviewUndo.value
    ) {
        if (!event.altKey) {
            event.preventDefault();
            void undoLastReview();
            return;
        }
    }

    if (isFinished.value || !currentCard.value) return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;

    if (event.key === 'ArrowLeft') {
        event.preventDefault();
        goToPrevCard();
        return;
    }

    if (event.key === 'ArrowRight') {
        event.preventDefault();
        goToNextCard();
        return;
    }

    if (event.code === 'Space') {
        event.preventDefault();
        flipCard();
        return;
    }

    if (!isFlipped.value || isCurrentRated.value) return;

    const keyMap: Record<string, ReviewRating> = {
        '1': 'again',
        '2': 'hard',
        '3': 'good',
        '4': 'easy',
    };

    const rating = keyMap[event.key];
    if (rating) {
        event.preventDefault();
        void rateCard(rating);
    }
}

function handleOnlineStatus(): void {
    isOnline.value = true;
    void syncPendingReviews();
}

function handleOfflineStatus(): void {
    isOnline.value = false;
}

onMounted(() => {
    window.addEventListener('keydown', handleKeydown);
    window.addEventListener('online', handleOnlineStatus);
    window.addEventListener('offline', handleOfflineStatus);
    void refreshPendingSyncCount().then(() => {
        if (isOnline.value && pendingSyncCount.value > 0) {
            void syncPendingReviews();
        }
    });
});
onBeforeUnmount(() => {
    window.removeEventListener('keydown', handleKeydown);
    window.removeEventListener('online', handleOnlineStatus);
    window.removeEventListener('offline', handleOfflineStatus);
    stopSpeech();
    resetCardTutor();
    reviewController?.abort();
    reviewController = null;
});
</script>

<template>
    <Head :title="`Study — ${headerTitle}`" />
    <div class="flex min-h-0 flex-1 flex-col">
        <!-- Slim Single-Row Focus Topbar -->
        <header class="sticky top-0 z-30 border-b border-border bg-card/95 backdrop-blur">
            <div class="mx-auto flex h-12 w-full max-w-5xl items-center justify-between gap-2 px-3 sm:gap-3 sm:px-6">
                <div class="flex min-w-0 items-center gap-1.5 sm:gap-2.5">
                    <Button as-child variant="ghost" size="sm" class="-ml-2 shrink-0 px-2">
                        <Link :href="backHref" prefetch>
                            <ArrowLeft />
                            <span class="hidden sm:inline">{{ backLabel }}</span>
                        </Link>
                    </Button>

                    <Separator orientation="vertical" class="h-4" />

                    <div class="flex min-w-0 items-center gap-2">
                        <BrandMark size="sm" :show-wordmark="false" class="hidden sm:inline-flex" />
                        <h1 class="truncate text-sm font-semibold text-foreground">{{ headerTitle }}</h1>
                        <Badge variant="secondary" class="hidden shrink-0 sm:inline-flex">
                            {{ modeBadgeLabel }}
                        </Badge>
                        <Badge
                            v-if="activeScheduler === 'fsrs'"
                            variant="outline"
                            class="hidden shrink-0 sm:inline-flex"
                        >
                            FSRS
                        </Badge>
                    </div>
                </div>

                <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
                    <Badge
                        v-if="!isOnline"
                        variant="warning"
                        class="gap-1 text-[11px]"
                        title="Reviews are saved offline on this device and will sync automatically when reconnected."
                    >
                        <WifiOff class="size-3" />
                        <span class="hidden sm:inline">Offline</span>
                    </Badge>
                    <Button
                        v-if="pendingSyncCount > 0"
                        type="button"
                        variant="outline"
                        size="xs"
                        class="h-7 gap-1 px-2 text-[11px]"
                        :disabled="!isOnline || isSyncingOffline"
                        :title="isOnline ? 'Sync queued offline reviews now' : 'Waiting for connection'"
                        @click="syncPendingReviews"
                    >
                        <RefreshCw class="size-3" :class="isSyncingOffline ? 'animate-spin' : ''" />
                        <span>{{ pendingSyncCount }} pending</span>
                    </Button>
                    <Button
                        v-if="lastReviewUndo"
                        type="button"
                        variant="outline"
                        size="xs"
                        class="h-7 gap-1 px-2 text-xs"
                        :disabled="isSubmitting || isUndoing"
                        title="Undo last rating (Z)"
                        @click="undoLastReview"
                    >
                        <Undo2 class="size-3.5" />
                        <span class="hidden sm:inline">Undo</span>
                    </Button>
                    <Button
                        v-if="!isFinished && remainingUnratedCount >= 2"
                        type="button"
                        variant="outline"
                        size="icon-xs"
                        class="size-7"
                        aria-label="Shuffle remaining cards"
                        title="Shuffle remaining cards"
                        @click="shuffleRemainingCards"
                    >
                        <Shuffle />
                    </Button>
                    <Button
                        v-if="!isFinished && entries.length > 0"
                        type="button"
                        :variant="isReversed ? 'secondary' : 'outline'"
                        size="icon-xs"
                        class="size-7"
                        :aria-pressed="isReversed"
                        aria-label="Reverse card sides"
                        :title="isReversed ? 'Showing Back → Front' : 'Reverse Front / Back'"
                        @click="toggleReverseMode"
                    >
                        <ArrowLeftRight />
                    </Button>
                    <Badge variant="outline" class="font-mono text-xs">
                        {{ completedCount }} / {{ initialCount }}
                        <span class="hidden sm:inline">mastered</span>
                    </Badge>
                    <Button
                        type="button"
                        variant="outline"
                        size="icon-xs"
                        class="size-7"
                        :aria-label="theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'"
                        @click="toggleTheme"
                    >
                        <Transition name="icon-swap" mode="out-in">
                            <Sun v-if="theme === 'dark'" key="sun" />
                            <Moon v-else key="moon" />
                        </Transition>
                    </Button>
                </div>
            </div>

            <Progress :model-value="progressPercent" class="h-1 rounded-none bg-secondary" />
        </header>

        <div class="mx-auto flex w-full max-w-4xl flex-1 flex-col justify-center px-4 py-5 sm:px-6">
            <Alert v-if="daily_limits && daily_limits.hidden_by_limit > 0" class="mb-4 py-2.5">
                <AlertDescription class="flex flex-wrap items-center justify-between gap-2 text-xs">
                    <span>
                        {{ daily_limits.hidden_by_limit }} more due card{{
                            daily_limits.hidden_by_limit === 1 ? '' : 's'
                        }}
                        deferred by your daily limits (today:
                        <template v-if="daily_limits.new_limit !== null">
                            {{ daily_limits.new_studied_today }}/{{ daily_limits.new_limit }} new
                        </template>
                        <template v-if="daily_limits.new_limit !== null && daily_limits.review_limit !== null">
                            ·
                        </template>
                        <template v-if="daily_limits.review_limit !== null">
                            {{ daily_limits.reviews_studied_today }}/{{ daily_limits.review_limit }} reviews
                        </template>
                        ).
                    </span>
                    <Link href="/settings" class="font-medium underline underline-offset-4 hover:text-foreground">
                        Adjust limits
                    </Link>
                </AlertDescription>
            </Alert>

            <Transition name="stage-fade" mode="out-in">
                <!-- Session Complete -->
                <Card v-if="isFinished" key="finished" class="mx-auto w-full max-w-xl py-6 text-center shadow-xs">
                    <CardHeader class="flex flex-col items-center gap-2 text-center">
                        <Badge variant="success" class="w-fit">
                            <CheckCircle2 animate-on-mount />
                            Session Complete
                        </Badge>
                        <CardTitle class="text-2xl">
                            {{ initialCount === 0 ? 'All caught up!' : 'Great study session!' }}
                        </CardTitle>
                        <p class="text-sm text-muted-foreground">
                            {{
                                initialCount === 0
                                    ? 'No cards are currently due for review in this deck.'
                                    : activeScheduler === 'fsrs'
                                      ? 'Your FSRS review intervals have been updated.'
                                      : 'Your SM-2 review intervals have been updated.'
                            }}
                        </p>
                    </CardHeader>

                    <CardContent v-if="initialCount > 0" class="flex flex-col gap-5">
                        <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                            <div class="rounded-lg border border-danger-border bg-danger-subtle p-3">
                                <p class="text-xs font-medium text-destructive">Again</p>
                                <p class="mt-1 font-mono text-2xl font-bold text-foreground">
                                    {{ sessionCounts.again }}
                                </p>
                            </div>
                            <div class="rounded-lg border border-warning-border bg-warning-subtle p-3">
                                <p class="text-xs font-medium text-warning">Hard</p>
                                <p class="mt-1 font-mono text-2xl font-bold text-foreground">
                                    {{ sessionCounts.hard }}
                                </p>
                            </div>
                            <div class="rounded-lg border border-success-border bg-success-subtle p-3">
                                <p class="text-xs font-medium text-success">Good</p>
                                <p class="mt-1 font-mono text-2xl font-bold text-foreground">
                                    {{ sessionCounts.good }}
                                </p>
                            </div>
                            <div class="rounded-lg border border-border bg-secondary p-3">
                                <p class="text-xs font-medium text-muted-foreground">Easy</p>
                                <p class="mt-1 font-mono text-2xl font-bold text-foreground">
                                    {{ sessionCounts.easy }}
                                </p>
                            </div>
                        </div>
                    </CardContent>

                    <CardFooter class="flex flex-col flex-wrap justify-center gap-2.5 sm:flex-row">
                        <Button
                            v-if="lastReviewUndo"
                            type="button"
                            variant="outline"
                            class="w-full sm:w-auto"
                            :disabled="isUndoing"
                            @click="undoLastReview"
                        >
                            <Undo2 />
                            Undo Last Rating
                        </Button>
                        <Button
                            v-if="deck && !practice_all && total_cards > 0"
                            as-child
                            variant="outline"
                            class="w-full sm:w-auto"
                        >
                            <Link :href="`/decks/${deck.id}/study?all=true`" prefetch>
                                Practice All ({{ total_cards }})
                            </Link>
                        </Button>
                        <Button
                            v-if="deck && study_mode !== 'hard' && total_cards > 0"
                            as-child
                            variant="outline"
                            class="w-full sm:w-auto"
                        >
                            <Link :href="`/decks/${deck.id}/study?mode=hard`" prefetch> Hard &amp; Lapsed </Link>
                        </Button>
                        <Button
                            v-if="deck && study_mode !== 'starred' && starredIds.size > 0"
                            as-child
                            variant="outline"
                            class="w-full sm:w-auto"
                        >
                            <Link :href="`/decks/${deck.id}/study?mode=starred`" prefetch>
                                <Star class="text-warning" />
                                Starred ({{ starredIds.size }})
                            </Link>
                        </Button>
                        <Button v-if="deck" as-child class="w-full sm:w-auto">
                            <Link :href="`/decks/${deck.id}/quiz`" prefetch> Test Yourself with Quiz </Link>
                        </Button>
                        <Button as-child :variant="deck ? 'ghost' : 'default'" class="w-full sm:w-auto">
                            <Link href="/dashboard" prefetch> Dashboard </Link>
                        </Button>
                    </CardFooter>
                </Card>

                <!-- Active Flashcard Stage -->
                <section
                    v-else-if="currentEntry && currentCard"
                    key="active"
                    class="flex flex-1 flex-col justify-center gap-4"
                >
                    <div
                        ref="swipeTarget"
                        class="relative touch-pan-y overflow-x-clip"
                        :class="isDragging ? 'cursor-grabbing select-none' : ''"
                    >
                        <Transition name="reveal-fade">
                            <div
                                v-if="isDragging && swipeIntent === 'prev'"
                                class="pointer-events-none absolute top-1/2 left-2.5 z-20 inline-flex -translate-y-1/2 items-center gap-1.5 rounded-full border px-3 py-1.5 text-xs font-medium shadow-sm backdrop-blur-sm transition-colors"
                                :class="
                                    isBlockedIntent
                                        ? 'border-border bg-muted/90 text-muted-foreground'
                                        : willCommit
                                          ? 'border-primary bg-primary text-primary-foreground'
                                          : 'border-border bg-card/95 text-foreground'
                                "
                            >
                                <ArrowLeft class="size-3.5" />
                                <span>{{ canGoPrev ? 'Previous' : 'Start of deck' }}</span>
                            </div>
                        </Transition>

                        <Transition name="reveal-fade">
                            <div
                                v-if="isDragging && swipeIntent === 'next'"
                                class="pointer-events-none absolute top-1/2 right-2.5 z-20 inline-flex -translate-y-1/2 items-center gap-1.5 rounded-full border px-3 py-1.5 text-xs font-medium shadow-sm backdrop-blur-sm transition-colors"
                                :class="
                                    isBlockedIntent
                                        ? 'border-border bg-muted/90 text-muted-foreground'
                                        : willCommit
                                          ? 'border-primary bg-primary text-primary-foreground'
                                          : 'border-border bg-card/95 text-foreground'
                                "
                            >
                                <span>{{ canGoNext ? 'Next' : 'End of deck' }}</span>
                                <ArrowRight class="size-3.5" />
                            </div>
                        </Transition>

                        <div :style="dragStyle">
                            <Transition :name="cardTransitionName" mode="out-in" @after-leave="resetDrag">
                                <div
                                    :key="currentEntry.uid"
                                    class="perspective-1000"
                                    :class="isDragging ? 'cursor-grabbing' : 'cursor-pointer'"
                                    @click="handleCardClick"
                                >
                                    <div
                                        class="transform-style-3d grid min-h-[340px] w-full transition-transform duration-500 ease-[cubic-bezier(0.22,1,0.36,1)] sm:min-h-[430px]"
                                        :class="isFlipped ? 'rotate-y-180' : ''"
                                    >
                                        <!-- Front Face -->
                                        <div
                                            class="backface-hidden col-start-1 row-start-1 flex flex-col justify-between rounded-xl border border-border bg-card p-5 shadow-xs sm:p-10"
                                        >
                                            <div
                                                class="flex items-center justify-between gap-2 text-xs font-semibold tracking-wider text-muted-foreground uppercase"
                                            >
                                                <div class="flex flex-wrap items-center gap-2">
                                                    <span>{{ isReversed ? 'Answer Prompt' : 'Question' }}</span>
                                                    <Badge
                                                        v-if="!deck && currentCard.deck_title"
                                                        variant="outline"
                                                        class="max-w-44 truncate text-[11px] font-medium tracking-normal normal-case"
                                                    >
                                                        {{ currentCard.deck_title }}
                                                    </Badge>
                                                    <Badge
                                                        v-if="currentEntry.rated !== null"
                                                        :variant="ratingBadgeVariant(currentEntry.rated)"
                                                        class="text-[11px] font-medium tracking-normal normal-case"
                                                    >
                                                        Rated · {{ RATING_LABELS[currentEntry.rated] }}
                                                    </Badge>
                                                </div>
                                                <div class="flex items-center gap-2">
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon-xs"
                                                        class="size-6 normal-case"
                                                        :class="
                                                            isCurrentStarred
                                                                ? 'text-warning hover:text-warning/80'
                                                                : 'text-muted-foreground hover:text-foreground'
                                                        "
                                                        :aria-label="
                                                            isCurrentStarred ? 'Unstar flashcard' : 'Star flashcard'
                                                        "
                                                        :aria-pressed="isCurrentStarred"
                                                        @click.stop="toggleCurrentStar"
                                                    >
                                                        <Star
                                                            class="size-3.5"
                                                            :class="isCurrentStarred ? 'fill-current' : ''"
                                                        />
                                                    </Button>
                                                    <Button
                                                        v-if="speechSupported"
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon-xs"
                                                        class="size-6 normal-case"
                                                        :aria-label="isSpeaking ? 'Stop reading' : 'Read aloud'"
                                                        @click.stop="speakActiveFace"
                                                    >
                                                        <VolumeX v-if="isSpeaking" class="size-3.5 text-primary" />
                                                        <Volume2 v-else class="size-3.5" />
                                                    </Button>
                                                    <span
                                                        class="la-trigger inline-flex items-center gap-1.5 font-normal normal-case"
                                                    >
                                                        <RotateCw class="size-3.5" />
                                                        <span class="sm:hidden">Tap to flip</span>
                                                        <span class="hidden items-center gap-1.5 sm:inline-flex">
                                                            Click or press <Kbd>Space</Kbd>
                                                        </span>
                                                    </span>
                                                </div>
                                            </div>

                                            <div class="my-auto flex flex-col items-center gap-5 py-6 text-center">
                                                <MarkdownContent
                                                    :content="promptText"
                                                    size="lg"
                                                    class="mx-auto max-w-2xl font-semibold"
                                                />

                                                <div v-if="!isReversed && currentCard.hint" class="w-full">
                                                    <Transition name="reveal-fade" mode="out-in">
                                                        <Button
                                                            v-if="!showHint"
                                                            key="hint-btn"
                                                            type="button"
                                                            variant="outline"
                                                            size="xs"
                                                            @click.stop="showHint = true"
                                                        >
                                                            <HelpCircle />
                                                            Show Hint
                                                        </Button>
                                                        <div
                                                            v-else
                                                            key="hint-text"
                                                            class="mx-auto max-w-lg rounded-lg border border-border bg-secondary px-3.5 py-2 text-xs font-medium text-foreground"
                                                        >
                                                            <span class="font-semibold">Hint: </span>
                                                            <MarkdownContent
                                                                :content="currentCard.hint"
                                                                size="xs"
                                                                :inline="true"
                                                                class="inline"
                                                            />
                                                        </div>
                                                    </Transition>
                                                </div>
                                            </div>

                                            <div
                                                class="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground"
                                            >
                                                <span>
                                                    Card {{ currentIndex + 1 }} of {{ entries.length }} ·
                                                    {{ remainingUnratedCount }} left
                                                </span>
                                                <div class="flex items-center gap-2">
                                                    <Badge
                                                        v-if="currentCard.source_citation"
                                                        variant="outline"
                                                        class="text-[10px] font-normal"
                                                    >
                                                        From {{ currentCard.source_citation }}
                                                    </Badge>
                                                    <span class="font-mono">
                                                        Chunk {{ currentCard.source_chunk_index + 1 }}
                                                    </span>
                                                </div>
                                            </div>
                                        </div>

                                        <!-- Back Face -->
                                        <div
                                            class="backface-hidden rotate-y-180 col-start-1 row-start-1 flex flex-col justify-between rounded-xl border-2 border-primary/80 bg-card p-5 shadow-xs sm:p-10"
                                        >
                                            <div
                                                class="flex items-center justify-between gap-2 text-xs font-semibold tracking-wider text-primary uppercase"
                                            >
                                                <div class="flex items-center gap-2">
                                                    <span>{{ isReversed ? 'Original Question' : 'Answer' }}</span>
                                                    <Badge
                                                        v-if="currentEntry.rated !== null"
                                                        :variant="ratingBadgeVariant(currentEntry.rated)"
                                                        class="text-[11px] font-medium tracking-normal normal-case"
                                                    >
                                                        Rated · {{ RATING_LABELS[currentEntry.rated] }}
                                                    </Badge>
                                                </div>
                                                <div class="flex items-center gap-2">
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon-xs"
                                                        class="size-6 normal-case"
                                                        :class="
                                                            isCurrentStarred
                                                                ? 'text-warning hover:text-warning/80'
                                                                : 'text-muted-foreground hover:text-foreground'
                                                        "
                                                        :aria-label="
                                                            isCurrentStarred ? 'Unstar flashcard' : 'Star flashcard'
                                                        "
                                                        :aria-pressed="isCurrentStarred"
                                                        @click.stop="toggleCurrentStar"
                                                    >
                                                        <Star
                                                            class="size-3.5"
                                                            :class="isCurrentStarred ? 'fill-current' : ''"
                                                        />
                                                    </Button>
                                                    <Button
                                                        v-if="speechSupported"
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon-xs"
                                                        class="size-6 normal-case"
                                                        :aria-label="isSpeaking ? 'Stop reading' : 'Read aloud'"
                                                        @click.stop="speakActiveFace"
                                                    >
                                                        <VolumeX v-if="isSpeaking" class="size-3.5 text-primary" />
                                                        <Volume2 v-else class="size-3.5" />
                                                    </Button>
                                                    <span class="font-normal text-muted-foreground normal-case">
                                                        <template v-if="isCurrentRated">Already rated</template>
                                                        <template v-else>
                                                            <span class="sm:hidden">Rate below</span>
                                                            <span class="hidden sm:inline">Rate 1–4 below</span>
                                                        </template>
                                                    </span>
                                                </div>
                                            </div>

                                            <div class="my-auto flex flex-col items-center gap-4 py-6 text-center">
                                                <MarkdownContent
                                                    :content="answerText"
                                                    size="lg"
                                                    class="mx-auto max-w-2xl font-semibold"
                                                />
                                                <div
                                                    v-if="currentCard.explanation"
                                                    class="mx-auto max-w-xl rounded-lg border border-border bg-muted/60 px-4 py-3 text-left text-foreground/90"
                                                >
                                                    <MarkdownContent :content="currentCard.explanation" size="sm" />
                                                </div>
                                            </div>

                                            <div
                                                class="flex items-center justify-between text-xs font-mono text-muted-foreground"
                                            >
                                                <span
                                                    v-if="
                                                        activeScheduler === 'fsrs' &&
                                                        (currentCard.fsrs_stability ?? 0) > 0
                                                    "
                                                >
                                                    FSRS S {{ Number(currentCard.fsrs_stability).toFixed(1) }}d · D
                                                    {{ Number(currentCard.fsrs_difficulty ?? 5).toFixed(1) }}
                                                </span>
                                                <span v-else>EF {{ currentCard.ease_factor.toFixed(2) }}</span>
                                                <span>Reps {{ currentCard.repetitions }}</span>
                                            </div>
                                        </div>
                                    </div>
                                </div>
                            </Transition>
                        </div>
                    </div>

                    <!-- Card Navigation Bar -->
                    <div class="flex items-center justify-between gap-2">
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            :disabled="!canGoPrev || isSubmitting"
                            @click="goToPrevCard(false)"
                        >
                            <ArrowLeft />
                            <span>Previous</span>
                        </Button>

                        <div class="flex flex-wrap items-center justify-center gap-2 text-xs text-muted-foreground">
                            <span class="hidden items-center gap-1.5 sm:inline-flex">
                                <Kbd>←</Kbd> <Kbd>→</Kbd> navigate
                            </span>
                            <span class="sm:hidden">Swipe to navigate</span>
                            <Button type="button" variant="outline" size="xs" @click="openCardTutor">
                                <MessageSquare class="size-3.5 text-primary" />
                                Ask AI
                            </Button>
                            <Button
                                v-if="isCurrentRated && nextUnratedIndex !== -1"
                                type="button"
                                variant="ghost"
                                size="xs"
                                :disabled="isSubmitting"
                                @click="jumpToNextUnrated"
                            >
                                Next unrated
                                <ArrowRight />
                            </Button>
                        </div>

                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            :disabled="!canGoNext || isSubmitting"
                            @click="goToNextCard(false)"
                        >
                            <span>Next</span>
                            <ArrowRight />
                        </Button>
                    </div>

                    <Alert v-if="submitError" variant="destructive" class="py-2.5">
                        <AlertDescription>{{ submitError }}</AlertDescription>
                    </Alert>

                    <!-- High-Contrast Rating Bar -->
                    <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                        <button
                            type="button"
                            :disabled="!isFlipped || isSubmitting || isUndoing || isCurrentRated"
                            class="flex flex-col items-center gap-1 rounded-lg border border-danger-border bg-danger-subtle px-3 py-3 text-foreground transition-all duration-150 hover:bg-destructive hover:text-destructive-foreground active:scale-[0.97] disabled:cursor-not-allowed"
                            :class="
                                currentEntry.rated === 'again'
                                    ? 'ring-2 ring-primary/60 disabled:opacity-90'
                                    : 'disabled:opacity-40'
                            "
                            @click="rateCard('again')"
                        >
                            <span class="text-sm font-semibold">Again</span>
                            <span class="inline-flex items-center gap-1 text-[11px] opacity-80">
                                <Kbd class="hidden h-4 min-w-4 px-1 text-[10px] sm:inline-flex">1</Kbd>
                                {{ ratingPreviews.again }}
                            </span>
                        </button>

                        <button
                            type="button"
                            :disabled="!isFlipped || isSubmitting || isUndoing || isCurrentRated"
                            class="flex flex-col items-center gap-1 rounded-lg border border-warning-border bg-warning-subtle px-3 py-3 text-foreground transition-all duration-150 hover:bg-warning hover:text-warning-foreground active:scale-[0.97] disabled:cursor-not-allowed"
                            :class="
                                currentEntry.rated === 'hard'
                                    ? 'ring-2 ring-primary/60 disabled:opacity-90'
                                    : 'disabled:opacity-40'
                            "
                            @click="rateCard('hard')"
                        >
                            <span class="text-sm font-semibold">Hard</span>
                            <span class="inline-flex items-center gap-1 text-[11px] opacity-80">
                                <Kbd class="hidden h-4 min-w-4 px-1 text-[10px] sm:inline-flex">2</Kbd>
                                {{ ratingPreviews.hard }}
                            </span>
                        </button>

                        <button
                            type="button"
                            :disabled="!isFlipped || isSubmitting || isUndoing || isCurrentRated"
                            class="flex flex-col items-center gap-1 rounded-lg border border-success-border bg-success-subtle px-3 py-3 text-foreground transition-all duration-150 hover:bg-success hover:text-success-foreground active:scale-[0.97] disabled:cursor-not-allowed"
                            :class="
                                currentEntry.rated === 'good'
                                    ? 'ring-2 ring-primary/60 disabled:opacity-90'
                                    : 'disabled:opacity-40'
                            "
                            @click="rateCard('good')"
                        >
                            <span class="text-sm font-semibold">Good</span>
                            <span class="inline-flex items-center gap-1 text-[11px] opacity-80">
                                <Kbd class="hidden h-4 min-w-4 px-1 text-[10px] sm:inline-flex">3</Kbd>
                                {{ ratingPreviews.good }}
                            </span>
                        </button>

                        <button
                            type="button"
                            :disabled="!isFlipped || isSubmitting || isUndoing || isCurrentRated"
                            class="flex flex-col items-center gap-1 rounded-lg border border-accent-border bg-accent-tint/50 px-3 py-3 text-foreground transition-all duration-150 hover:border-primary hover:bg-primary hover:text-primary-foreground active:scale-[0.97] disabled:cursor-not-allowed"
                            :class="
                                currentEntry.rated === 'easy'
                                    ? 'ring-2 ring-primary/60 disabled:opacity-90'
                                    : 'disabled:opacity-40'
                            "
                            @click="rateCard('easy')"
                        >
                            <span class="text-sm font-semibold">Easy</span>
                            <span class="inline-flex items-center gap-1 text-[11px] opacity-80">
                                <Kbd class="hidden h-4 min-w-4 px-1 text-[10px] sm:inline-flex">4</Kbd>
                                {{ ratingPreviews.easy }}
                            </span>
                        </button>
                    </div>
                </section>
            </Transition>
        </div>

        <Sheet :open="tutorOpen" @update:open="handleTutorSheetChange">
            <SheetContent side="right" class="flex w-full flex-col gap-0 p-0 sm:max-w-md">
                <SheetHeader class="border-b border-border px-4 py-3.5">
                    <SheetTitle class="flex items-center gap-2 text-base">
                        <Sparkles :animate="tutorStreaming" class="size-4 text-brand-spark" />
                        Card AI Tutor
                    </SheetTitle>
                    <SheetDescription class="line-clamp-2 text-xs">
                        {{ currentCard?.front ?? 'Ask a question about this flashcard.' }}
                    </SheetDescription>
                </SheetHeader>

                <ScrollArea type="auto" class="min-h-0 flex-1 px-4 py-3">
                    <div class="flex flex-col gap-3">
                        <p v-if="currentCardTutorMessages.length === 0" class="text-xs text-muted-foreground">
                            Need a clearer mental model, mnemonic, or real-world example for this card? Pick a quick
                            prompt or ask anything below.
                        </p>

                        <div
                            v-for="(turn, turnIdx) in currentCardTutorMessages"
                            :key="turnIdx"
                            class="rounded-lg px-3 py-2 text-xs"
                            :class="
                                turn.role === 'user'
                                    ? 'ml-6 bg-primary text-primary-foreground'
                                    : 'mr-2 border border-border bg-muted/50 text-foreground'
                            "
                        >
                            <p v-if="turn.role === 'user'" class="whitespace-pre-wrap">{{ turn.content }}</p>
                            <p v-else-if="!turn.content && tutorStreaming" class="text-muted-foreground">Thinking…</p>
                            <MarkdownContent v-else :content="turn.content" size="xs" />
                        </div>

                        <p v-if="tutorError" class="text-xs text-destructive">{{ tutorError }}</p>

                        <div class="flex flex-wrap gap-1.5 pt-1">
                            <button
                                v-for="chip in tutorQuickPrompts"
                                :key="chip"
                                type="button"
                                :disabled="tutorStreaming"
                                class="rounded-full border border-border bg-secondary/60 px-2.5 py-1 text-[11px] font-medium text-foreground transition hover:bg-accent disabled:opacity-50"
                                @click="sendCardTutorMessage(chip)"
                            >
                                {{ chip }}
                            </button>
                        </div>
                    </div>
                </ScrollArea>

                <form
                    class="flex shrink-0 items-center gap-2 border-t border-border bg-card p-3"
                    @submit.prevent="sendCardTutorMessage()"
                >
                    <Input
                        v-model="tutorDraft"
                        type="text"
                        maxlength="1000"
                        :disabled="tutorStreaming"
                        placeholder="Ask AI about this card…"
                        class="h-9 flex-1 text-xs"
                    />
                    <Button
                        type="submit"
                        size="icon-sm"
                        :disabled="!tutorDraft.trim() || tutorStreaming"
                        aria-label="Send message to card tutor"
                    >
                        <Send class="size-3.5" />
                    </Button>
                </form>
            </SheetContent>
        </Sheet>
    </div>
</template>

<style scoped>
.perspective-1000 {
    perspective: 1000px;
}
.transform-style-3d {
    transform-style: preserve-3d;
}
.backface-hidden {
    backface-visibility: hidden;
}
.rotate-y-180 {
    transform: rotateY(180deg);
}
</style>
