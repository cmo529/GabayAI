<script setup lang="ts">
import { Head, Link } from '@inertiajs/vue3';
import { ArrowLeft, CheckCircle2, HelpCircle, Moon, RotateCw, Sun } from '@/components/icons';
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Kbd } from '@/components/ui/kbd';
import { Progress } from '@/components/ui/progress';
import { Separator } from '@/components/ui/separator';
import { useTheme } from '@/composables/useTheme';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import type { Deck, Flashcard, ReviewRating } from '@/types/gabay';

const props = defineProps<{
    deck: Deck;
    cards: Flashcard[];
    total_cards: number;
    practice_all: boolean;
}>();

const { theme, toggleTheme } = useTheme();
const { notifyApiError } = useToast();

const queue = ref<Flashcard[]>([...props.cards]);
const isFlipped = ref(false);
const showHint = ref(false);
const isSubmitting = ref(false);
const submitError = ref<string | null>(null);

const sessionCounts = ref<Record<ReviewRating, number>>({
    again: 0,
    hard: 0,
    good: 0,
    easy: 0,
});

const completedCount = ref(0);
const cardTurn = ref(0);
const initialCount = props.cards.length;
let reviewController: AbortController | null = null;

const currentCard = computed(() => queue.value[0] ?? null);
const isFinished = computed(() => queue.value.length === 0);

const progressPercent = computed(() => {
    if (initialCount === 0) return 100;
    return Math.min(100, Math.round((completedCount.value / initialCount) * 100));
});

function flipCard(): void {
    if (!currentCard.value || isSubmitting.value) return;
    isFlipped.value = !isFlipped.value;
}

async function rateCard(rating: ReviewRating): Promise<void> {
    const card = currentCard.value;
    if (!card || !isFlipped.value || isSubmitting.value) return;

    reviewController?.abort();
    const controller = new AbortController();
    reviewController = controller;
    isSubmitting.value = true;
    submitError.value = null;

    try {
        const res = await fetch(`/flashcards/${card.id}/reviews`, {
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

        const updated = (await res.json()) as {
            ease_factor: number;
            interval_days: number;
            repetitions: number;
            next_review_at: string;
        };

        if (controller.signal.aborted) {
            return;
        }

        sessionCounts.value[rating] += 1;
        const finishedCard = queue.value.shift();

        if (rating === 'again' && finishedCard) {
            const updatedCard: Flashcard = {
                ...finishedCard,
                ease_factor: updated.ease_factor,
                interval_days: updated.interval_days,
                repetitions: updated.repetitions,
                next_review_at: updated.next_review_at,
            };
            const reinsertAt = Math.min(2, queue.value.length);
            queue.value.splice(reinsertAt, 0, updatedCard);
        } else {
            completedCount.value += 1;
        }

        isFlipped.value = false;
        showHint.value = false;
        cardTurn.value += 1;
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') {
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

function handleKeydown(event: KeyboardEvent): void {
    if (isFinished.value || !currentCard.value) return;
    const tag = (event.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;

    if (event.code === 'Space') {
        event.preventDefault();
        flipCard();
        return;
    }

    if (!isFlipped.value) return;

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

onMounted(() => window.addEventListener('keydown', handleKeydown));
onBeforeUnmount(() => {
    window.removeEventListener('keydown', handleKeydown);
    reviewController?.abort();
    reviewController = null;
});
</script>

<template>
    <Head :title="`Study — ${deck.title}`" />
    <div class="flex min-h-0 flex-1 flex-col">
        <!-- Slim Single-Row Focus Topbar -->
        <header class="sticky top-0 z-30 border-b border-border bg-card/95 backdrop-blur">
            <div class="mx-auto flex h-12 w-full max-w-5xl items-center justify-between gap-2 px-3 sm:gap-3 sm:px-6">
                <div class="flex min-w-0 items-center gap-1.5 sm:gap-2.5">
                    <Button as-child variant="ghost" size="sm" class="-ml-2 shrink-0 px-2">
                        <Link :href="`/decks/${deck.id}`" prefetch>
                            <ArrowLeft />
                            <span class="hidden sm:inline">Deck</span>
                        </Link>
                    </Button>

                    <Separator orientation="vertical" class="h-4" />

                    <div class="flex min-w-0 items-center gap-2">
                        <BrandMark size="sm" :show-wordmark="false" class="hidden sm:inline-flex" />
                        <h1 class="truncate text-sm font-semibold text-foreground">{{ deck.title }}</h1>
                        <Badge variant="secondary" class="hidden shrink-0 sm:inline-flex">
                            {{ practice_all ? 'Practice All' : 'Spaced Repetition' }}
                        </Badge>
                    </div>
                </div>

                <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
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
                            v-if="!practice_all && total_cards > 0"
                            as-child
                            variant="outline"
                            class="w-full sm:w-auto"
                        >
                            <Link :href="`/decks/${deck.id}/study?all=true`" prefetch>
                                Practice All ({{ total_cards }})
                            </Link>
                        </Button>
                        <Button as-child class="w-full sm:w-auto">
                            <Link :href="`/decks/${deck.id}/quiz`" prefetch> Test Yourself with Quiz </Link>
                        </Button>
                        <Button as-child variant="ghost" class="w-full sm:w-auto">
                            <Link href="/dashboard" prefetch> Dashboard </Link>
                        </Button>
                    </CardFooter>
                </Card>

                <!-- Active Flashcard Stage -->
                <section v-else-if="currentCard" key="active" class="flex flex-1 flex-col justify-center gap-4">
                    <Transition name="card-swap" mode="out-in">
                        <div
                            :key="`${currentCard.id}-${cardTurn}`"
                            class="perspective-1000 cursor-pointer"
                            @click="flipCard"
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
                                        <span>Question</span>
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

                                    <div class="my-auto flex flex-col items-center gap-5 py-6 text-center">
                                        <p
                                            class="max-w-2xl text-xl leading-relaxed font-semibold break-words text-foreground sm:text-2xl"
                                        >
                                            {{ currentCard.front }}
                                        </p>

                                        <div v-if="currentCard.hint" class="w-full">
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
                                                <p
                                                    v-else
                                                    key="hint-text"
                                                    class="mx-auto max-w-lg rounded-lg border border-border bg-secondary px-3.5 py-2 text-xs font-medium break-words text-foreground"
                                                >
                                                    Hint: {{ currentCard.hint }}
                                                </p>
                                            </Transition>
                                        </div>
                                    </div>

                                    <div class="flex items-center justify-between text-xs text-muted-foreground">
                                        <span>{{ queue.length }} remaining in queue</span>
                                        <span class="font-mono">Chunk {{ currentCard.source_chunk_index + 1 }}</span>
                                    </div>
                                </div>

                                <!-- Back Face -->
                                <div
                                    class="backface-hidden rotate-y-180 col-start-1 row-start-1 flex flex-col justify-between rounded-xl border-2 border-primary/80 bg-card p-5 shadow-xs sm:p-10"
                                >
                                    <div
                                        class="flex items-center justify-between gap-2 text-xs font-semibold tracking-wider text-primary uppercase"
                                    >
                                        <span>Answer</span>
                                        <span class="font-normal text-muted-foreground normal-case">
                                            <span class="sm:hidden">Rate below</span>
                                            <span class="hidden sm:inline">Rate 1–4 below</span>
                                        </span>
                                    </div>

                                    <div class="my-auto flex flex-col items-center gap-4 py-6 text-center">
                                        <p
                                            class="max-w-2xl text-xl leading-relaxed font-semibold break-words text-foreground sm:text-2xl"
                                        >
                                            {{ currentCard.back }}
                                        </p>
                                        <p
                                            v-if="currentCard.explanation"
                                            class="mx-auto max-w-xl rounded-lg border border-border bg-muted/60 px-4 py-3 text-sm leading-relaxed break-words text-foreground/90"
                                        >
                                            {{ currentCard.explanation }}
                                        </p>
                                    </div>

                                    <div
                                        class="flex items-center justify-between text-xs font-mono text-muted-foreground"
                                    >
                                        <span>EF {{ currentCard.ease_factor.toFixed(2) }}</span>
                                        <span>Reps {{ currentCard.repetitions }}</span>
                                    </div>
                                </div>
                            </div>
                        </div>
                    </Transition>

                    <Alert v-if="submitError" variant="destructive" class="py-2.5">
                        <AlertDescription>{{ submitError }}</AlertDescription>
                    </Alert>

                    <!-- High-Contrast Rating Bar -->
                    <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                        <button
                            type="button"
                            :disabled="!isFlipped || isSubmitting"
                            class="flex flex-col items-center gap-1 rounded-lg border border-danger-border bg-danger-subtle px-3 py-3 text-foreground transition-all duration-150 hover:bg-destructive hover:text-destructive-foreground active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40"
                            @click="rateCard('again')"
                        >
                            <span class="text-sm font-semibold">Again</span>
                            <span class="inline-flex items-center gap-1 text-[11px] opacity-80">
                                <Kbd class="hidden h-4 min-w-4 px-1 text-[10px] sm:inline-flex">1</Kbd> 10m
                            </span>
                        </button>

                        <button
                            type="button"
                            :disabled="!isFlipped || isSubmitting"
                            class="flex flex-col items-center gap-1 rounded-lg border border-warning-border bg-warning-subtle px-3 py-3 text-foreground transition-all duration-150 hover:bg-warning hover:text-warning-foreground active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40"
                            @click="rateCard('hard')"
                        >
                            <span class="text-sm font-semibold">Hard</span>
                            <span class="inline-flex items-center gap-1 text-[11px] opacity-80">
                                <Kbd class="hidden h-4 min-w-4 px-1 text-[10px] sm:inline-flex">2</Kbd> Harder
                            </span>
                        </button>

                        <button
                            type="button"
                            :disabled="!isFlipped || isSubmitting"
                            class="flex flex-col items-center gap-1 rounded-lg border border-success-border bg-success-subtle px-3 py-3 text-foreground transition-all duration-150 hover:bg-success hover:text-success-foreground active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40"
                            @click="rateCard('good')"
                        >
                            <span class="text-sm font-semibold">Good</span>
                            <span class="inline-flex items-center gap-1 text-[11px] opacity-80">
                                <Kbd class="hidden h-4 min-w-4 px-1 text-[10px] sm:inline-flex">3</Kbd> Normal
                            </span>
                        </button>

                        <button
                            type="button"
                            :disabled="!isFlipped || isSubmitting"
                            class="flex flex-col items-center gap-1 rounded-lg border border-accent-border bg-accent-tint/50 px-3 py-3 text-foreground transition-all duration-150 hover:border-primary hover:bg-primary hover:text-primary-foreground active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40"
                            @click="rateCard('easy')"
                        >
                            <span class="text-sm font-semibold">Easy</span>
                            <span class="inline-flex items-center gap-1 text-[11px] opacity-80">
                                <Kbd class="hidden h-4 min-w-4 px-1 text-[10px] sm:inline-flex">4</Kbd> Longer
                            </span>
                        </button>
                    </div>
                </section>
            </Transition>
        </div>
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
