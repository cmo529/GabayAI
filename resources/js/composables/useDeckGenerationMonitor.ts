import { computed, onBeforeUnmount, ref, watch } from 'vue';

import { useToast } from '@/composables/useToast';
import { classifyApiError } from '@/lib/apiErrors';
import type { AiProvider, DeckGenerationNotice, DeckStatus } from '@/types/gabay';

export interface MonitoredDeck {
    id: number;
    title: string;
    ai_provider: AiProvider;
    model_name: string;
    status: DeckStatus;
    total_chunks: number;
    completed_chunks: number;
    error_message: string | null;
    updated_at: string;
}

interface TrackedState {
    status: DeckStatus;
    completedChunks: number;
    sinceMs: number;
}

const PENDING_SLOW_MS = 25_000;
const PROCESSING_SLOW_MS = 45_000;
const VERY_SLOW_MS = 120_000;
const PENDING_CATCHUP_DELAY_MS = 2_500;
const ACTIVE_RECONCILE_INTERVAL_MS = 8_000;
const MIN_RECONCILE_GAP_MS = 1_500;

// Module-level tracking so navigating between Dashboard and Deck Show preserves elapsed timing and notices.
const notifiedStages = new Set<string>();
const trackedDecks = new Map<number, TrackedState>();
const latestNotices = ref<Map<number, DeckGenerationNotice>>(new Map());

export function recordDeckNotice(notice: DeckGenerationNotice): void {
    const existing = latestNotices.value.get(notice.deck_id);
    if (notice.code === 'slow_generation' && existing && existing.code !== 'slow_generation') {
        return;
    }
    const next = new Map(latestNotices.value);
    next.set(notice.deck_id, notice);
    latestNotices.value = next;
}

export function clearDeckNotice(deckId: number): void {
    if (!latestNotices.value.has(deckId)) {
        return;
    }
    const next = new Map(latestNotices.value);
    next.delete(deckId);
    latestNotices.value = next;
}

function resolveActiveNotice(deck: MonitoredDeck): DeckGenerationNotice | null {
    const recorded = latestNotices.value.get(deck.id);
    if (recorded && recorded.code !== 'slow_generation') {
        return recorded;
    }

    if (deck.error_message && (deck.status === 'pending' || deck.status === 'processing')) {
        const classified = classifyApiError(deck.error_message, 'AI provider issue');
        return {
            deck_id: deck.id,
            user_id: 0,
            deck_title: deck.title,
            level: 'warning',
            code: 'api_notice',
            title: classified.title,
            message: classified.description,
            retrying: true,
        };
    }

    return null;
}

function providerLabel(provider: AiProvider): string {
    return provider === 'google_ai_studio' ? 'Google AI Studio' : 'Ollama';
}

function parseTimestampMs(iso: string): number {
    const parsed = Date.parse(iso);
    if (Number.isNaN(parsed)) {
        return Date.now();
    }
    return Math.min(Date.now(), parsed);
}

export function useDeckGenerationMonitor(
    decksSource: () => MonitoredDeck[],
    options?: { isDetailPage?: boolean; onReconcileActive?: () => void },
) {
    const { toastWarning, notifyApiError, dismissToastByKey } = useToast();
    const isDetailPage = options?.isDetailPage ?? false;
    const onReconcileActive = options?.onReconcileActive;

    const slowDeckIds = ref<Set<number>>(new Set());
    const elapsedSecondsByDeck = ref<Map<number, number>>(new Map());

    let intervalId: number | null = null;
    let pendingCatchupTimer: number | null = null;
    let activeReconcileInterval: number | null = null;
    let lastActivityOrReconcileMs = 0;
    let reconciledPendingSignature: string | null = null;

    function hasActiveDecks(): boolean {
        return decksSource().some((deck) => deck.status === 'pending' || deck.status === 'processing');
    }

    function triggerReconcile(): void {
        if (!onReconcileActive || typeof window === 'undefined') {
            return;
        }
        if (typeof document !== 'undefined' && document.hidden) {
            return;
        }
        if (!hasActiveDecks()) {
            return;
        }
        const now = Date.now();
        if (now - lastActivityOrReconcileMs < MIN_RECONCILE_GAP_MS) {
            return;
        }
        lastActivityOrReconcileMs = now;
        onReconcileActive();
    }

    function clearPendingCatchupTimer(): void {
        if (pendingCatchupTimer !== null && typeof window !== 'undefined') {
            window.clearTimeout(pendingCatchupTimer);
            pendingCatchupTimer = null;
        }
    }

    function stopActiveReconcileInterval(): void {
        if (activeReconcileInterval !== null && typeof window !== 'undefined') {
            window.clearInterval(activeReconcileInterval);
            activeReconcileInterval = null;
        }
    }

    function clearReconcileTimers(): void {
        clearPendingCatchupTimer();
        stopActiveReconcileInterval();
    }

    function ensureActiveReconcileInterval(): void {
        if (!onReconcileActive || typeof window === 'undefined' || activeReconcileInterval !== null) {
            return;
        }
        activeReconcileInterval = window.setInterval(() => {
            triggerReconcile();
        }, ACTIVE_RECONCILE_INTERVAL_MS);
    }

    function handleVisibilityChange(): void {
        if (typeof document !== 'undefined' && !document.hidden) {
            triggerReconcile();
        }
    }

    if (typeof document !== 'undefined' && onReconcileActive) {
        document.addEventListener('visibilitychange', handleVisibilityChange);
    }

    function stopTicker(): void {
        if (intervalId !== null && typeof window !== 'undefined') {
            window.clearInterval(intervalId);
            intervalId = null;
        }
    }

    function evaluateNow(): void {
        const decks = decksSource();
        const now = Date.now();
        const nextSlow = new Set<number>();
        const nextElapsed = new Map<number, number>();
        let hasActive = false;

        for (const deck of decks) {
            if (deck.status !== 'pending' && deck.status !== 'processing') {
                continue;
            }
            hasActive = true;

            let state = trackedDecks.get(deck.id);
            if (!state) {
                state = {
                    status: deck.status,
                    completedChunks: deck.completed_chunks,
                    sinceMs: parseTimestampMs(deck.updated_at),
                };
                trackedDecks.set(deck.id, state);
            }

            const elapsedMs = Math.max(0, now - state.sinceMs);
            nextElapsed.set(deck.id, Math.floor(elapsedMs / 1000));

            const activeNotice = resolveActiveNotice(deck);
            if (activeNotice) {
                dismissToastByKey(`deck-${deck.id}-slow`);
                continue;
            }

            const thresholdMs = deck.status === 'pending' ? PENDING_SLOW_MS : PROCESSING_SLOW_MS;
            if (elapsedMs >= thresholdMs) {
                nextSlow.add(deck.id);

                const stage: 'slow' | 'very_slow' = elapsedMs >= VERY_SLOW_MS ? 'very_slow' : 'slow';
                const dedupeKey = `${deck.id}:${deck.status}:${deck.completed_chunks}:${stage}`;

                if (!notifiedStages.has(dedupeKey)) {
                    notifiedStages.add(dedupeKey);

                    const action = isDetailPage ? undefined : { label: 'View Deck', href: `/decks/${deck.id}` };

                    if (deck.status === 'pending') {
                        toastWarning(
                            'Deck generation is taking longer than usual',
                            `"${deck.title}" is still waiting in the queue. Ensure the background queue worker is running or wait a moment.`,
                            {
                                key: `deck-${deck.id}-slow`,
                                duration: 10_000,
                                action,
                            },
                        );
                    } else if (stage === 'very_slow') {
                        toastWarning(
                            'Deck generation is still running slowly',
                            `"${deck.title}" has been generating for over 2 minutes with ${providerLabel(deck.ai_provider)} (${deck.model_name}). High model demand or large source material may cause delays.`,
                            {
                                key: `deck-${deck.id}-slow`,
                                duration: 10_000,
                                action,
                            },
                        );
                    } else {
                        const stepInfo =
                            deck.total_chunks > 0
                                ? ` (step ${Math.min(deck.completed_chunks + 1, deck.total_chunks)} of ${deck.total_chunks})`
                                : '';
                        toastWarning(
                            'Deck generation is taking longer than expected',
                            `"${deck.title}"${stepInfo} is taking a while with ${providerLabel(deck.ai_provider)} (${deck.model_name}). High demand or large notes can slow generation.`,
                            {
                                key: `deck-${deck.id}-slow`,
                                duration: 9_000,
                                action,
                            },
                        );
                    }
                }
            }
        }

        slowDeckIds.value = nextSlow;
        elapsedSecondsByDeck.value = nextElapsed;

        if (!hasActive) {
            stopTicker();
        }
    }

    function ensureTicker(): void {
        if (typeof window === 'undefined' || intervalId !== null) return;
        intervalId = window.setInterval(() => {
            evaluateNow();
        }, 1000);
    }

    const activeNoticeByDeck = computed(() => {
        const map = new Map<number, DeckGenerationNotice>();
        for (const deck of decksSource()) {
            if (deck.status === 'pending' || deck.status === 'processing') {
                const notice = resolveActiveNotice(deck);
                if (notice) {
                    map.set(deck.id, notice);
                }
            }
        }
        return map;
    });

    watch(
        [decksSource, latestNotices],
        ([decks]) => {
            let hasActive = false;
            const pendingIds: number[] = [];

            for (const deck of decks) {
                const prev = trackedDecks.get(deck.id);

                if (deck.status === 'pending' || deck.status === 'processing') {
                    hasActive = true;
                    if (deck.status === 'pending') {
                        pendingIds.push(deck.id);
                    }

                    if (!prev) {
                        trackedDecks.set(deck.id, {
                            status: deck.status,
                            completedChunks: deck.completed_chunks,
                            sinceMs: parseTimestampMs(deck.updated_at),
                        });
                    } else if (prev.status !== deck.status || prev.completedChunks !== deck.completed_chunks) {
                        lastActivityOrReconcileMs = Date.now();
                        trackedDecks.set(deck.id, {
                            status: deck.status,
                            completedChunks: deck.completed_chunks,
                            sinceMs: Date.now(),
                        });
                        dismissToastByKey(`deck-${deck.id}-slow`);
                        if (prev.completedChunks !== deck.completed_chunks) {
                            clearDeckNotice(deck.id);
                            dismissToastByKey(`deck-${deck.id}-api`);
                        }
                    }
                } else if (prev) {
                    dismissToastByKey(`deck-${deck.id}-slow`);
                    clearDeckNotice(deck.id);
                    if (deck.status === 'ready') {
                        dismissToastByKey(`deck-${deck.id}-api`);
                    } else if (deck.status === 'failed' && prev.status !== 'failed') {
                        const action = isDetailPage ? undefined : { label: 'Inspect Deck', href: `/decks/${deck.id}` };
                        notifyApiError(
                            deck.error_message
                                ? `"${deck.title}": ${deck.error_message}`
                                : `Deck "${deck.title}" failed during generation.`,
                            {
                                fallbackTitle: 'Deck generation failed',
                                key: `deck-${deck.id}-api`,
                                action,
                                duration: 10_000,
                            },
                        );
                    }
                    trackedDecks.delete(deck.id);
                }
            }

            if (pendingIds.length > 0 && onReconcileActive && typeof window !== 'undefined') {
                const pendingSignature = pendingIds.join(',');
                if (reconciledPendingSignature !== pendingSignature) {
                    clearPendingCatchupTimer();
                    reconciledPendingSignature = pendingSignature;
                    pendingCatchupTimer = window.setTimeout(() => {
                        pendingCatchupTimer = null;
                        triggerReconcile();
                    }, PENDING_CATCHUP_DELAY_MS);
                }
            } else {
                clearPendingCatchupTimer();
                reconciledPendingSignature = null;
            }

            if (hasActive) {
                evaluateNow();
                ensureTicker();
                ensureActiveReconcileInterval();
            } else {
                slowDeckIds.value = new Set();
                elapsedSecondsByDeck.value = new Map();
                stopTicker();
                stopActiveReconcileInterval();
            }
        },
        { immediate: true, deep: true },
    );

    onBeforeUnmount(() => {
        stopTicker();
        clearReconcileTimers();
        if (typeof document !== 'undefined' && onReconcileActive) {
            document.removeEventListener('visibilitychange', handleVisibilityChange);
        }
    });

    return {
        slowDeckIds: computed(() => slowDeckIds.value),
        elapsedSecondsByDeck: computed(() => elapsedSecondsByDeck.value),
        activeNoticeByDeck,
    };
}
