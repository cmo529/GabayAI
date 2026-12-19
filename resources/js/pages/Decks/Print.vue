<script setup lang="ts">
import { Head, Link } from '@inertiajs/vue3';
import { ArrowLeft, Printer } from '@/components/icons';
import { computed, ref } from 'vue';

import MarkdownContent from '@/components/MarkdownContent.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { Label } from '@/components/ui/label';
import { formatDateTime } from '@/lib/formatters';
import { resolveCorrectIndices } from '@/lib/quiz';
import type { Deck, DeckAuthor, DeckTagBrief, Flashcard, QuizQuestion } from '@/types/gabay';

const props = defineProps<{
    deck: Deck;
    author: DeckAuthor;
    deck_tags: DeckTagBrief[];
    flashcards: Flashcard[];
    quiz_questions: QuizQuestion[];
    generated_at: string;
}>();

const includeFlashcards = ref(true);
const includeCardAnswers = ref(true);
const includeQuiz = ref(true);
const includeQuizKey = ref(true);
const compactTwoColumns = ref(false);

const hasFlashcards = computed(() => props.flashcards.length > 0);
const hasQuiz = computed(() => props.quiz_questions.length > 0);

function triggerPrint(): void {
    if (typeof window !== 'undefined') {
        window.print();
    }
}

function optionLetter(index: number): string {
    return String.fromCharCode(65 + index);
}

function questionTypeLabel(type: QuizQuestion['question_type']): string {
    switch (type) {
        case 'single_choice':
            return 'Multiple Choice';
        case 'multiple_select':
            return 'Multiple Select';
        case 'true_false':
            return 'True / False';
        case 'matching':
            return 'Matching';
        case 'short_answer':
            return 'Short Answer';
    }
}
</script>

<template>
    <Head :title="`Print — ${deck.title}`" />
    <div class="min-h-dvh bg-white text-slate-900">
        <!-- Interactive Print Controls (hidden when printing) -->
        <header class="no-print sticky top-0 z-20 border-b border-slate-200 bg-white/95 backdrop-blur">
            <div class="mx-auto flex max-w-5xl flex-col gap-3 px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
                <div class="flex items-center gap-2.5">
                    <Button
                        as-child
                        variant="outline"
                        size="sm"
                        class="border-slate-300 bg-white text-slate-900 hover:bg-slate-100"
                    >
                        <Link :href="`/decks/${deck.id}`">
                            <ArrowLeft />
                            Back to Deck
                        </Link>
                    </Button>
                    <div class="min-w-0">
                        <h1 class="truncate text-sm font-semibold text-slate-900">Printable Study Sheet</h1>
                        <p class="truncate text-xs text-slate-500">{{ deck.title }}</p>
                    </div>
                </div>

                <div class="flex flex-wrap items-center gap-4">
                    <div v-if="hasFlashcards" class="flex items-center gap-2">
                        <Switch
                            id="print-include-cards"
                            :model-value="includeFlashcards"
                            @update:model-value="includeFlashcards = Boolean($event)"
                        />
                        <Label for="print-include-cards" class="cursor-pointer text-xs text-slate-700">
                            Flashcards
                        </Label>
                    </div>

                    <div v-if="hasFlashcards && includeFlashcards" class="flex items-center gap-2">
                        <Switch
                            id="print-card-answers"
                            :model-value="includeCardAnswers"
                            @update:model-value="includeCardAnswers = Boolean($event)"
                        />
                        <Label for="print-card-answers" class="cursor-pointer text-xs text-slate-700">
                            Card Answers
                        </Label>
                    </div>

                    <div v-if="hasFlashcards && includeFlashcards" class="flex items-center gap-2">
                        <Switch
                            id="print-compact-cols"
                            :model-value="compactTwoColumns"
                            @update:model-value="compactTwoColumns = Boolean($event)"
                        />
                        <Label for="print-compact-cols" class="cursor-pointer text-xs text-slate-700">
                            2 Columns
                        </Label>
                    </div>

                    <div v-if="hasQuiz" class="flex items-center gap-2">
                        <Switch
                            id="print-include-quiz"
                            :model-value="includeQuiz"
                            @update:model-value="includeQuiz = Boolean($event)"
                        />
                        <Label for="print-include-quiz" class="cursor-pointer text-xs text-slate-700"> Quiz </Label>
                    </div>

                    <div v-if="hasQuiz && includeQuiz" class="flex items-center gap-2">
                        <Switch
                            id="print-quiz-key"
                            :model-value="includeQuizKey"
                            @update:model-value="includeQuizKey = Boolean($event)"
                        />
                        <Label for="print-quiz-key" class="cursor-pointer text-xs text-slate-700"> Answer Key </Label>
                    </div>

                    <Button type="button" size="sm" @click="triggerPrint">
                        <Printer />
                        Print / Save PDF
                    </Button>
                </div>
            </div>
        </header>

        <!-- Printable Study Sheet -->
        <main class="mx-auto max-w-4xl px-6 py-8">
            <section class="border-b-2 border-slate-900 pb-5">
                <div class="flex flex-wrap items-start justify-between gap-4">
                    <div>
                        <p class="text-[11px] font-semibold tracking-wider text-slate-500 uppercase">
                            GabayAI Study Sheet
                        </p>
                        <h2 class="mt-1 text-2xl font-bold tracking-tight text-slate-900">{{ deck.title }}</h2>
                        <p v-if="deck.description" class="mt-1.5 text-sm text-slate-600">
                            {{ deck.description }}
                        </p>
                    </div>
                    <div class="text-right text-xs text-slate-500">
                        <p>Author: {{ author.name }}</p>
                        <p class="mt-0.5">Generated: {{ formatDateTime(generated_at) }}</p>
                        <p class="mt-0.5 font-mono">
                            {{ flashcards.length }} cards · {{ quiz_questions.length }} questions
                        </p>
                    </div>
                </div>

                <div v-if="deck_tags.length > 0" class="mt-3 flex flex-wrap gap-1.5">
                    <Badge
                        v-for="tag in deck_tags"
                        :key="tag.id"
                        variant="outline"
                        class="border-slate-300 bg-slate-50 text-[11px] text-slate-700"
                    >
                        {{ tag.name }}
                    </Badge>
                </div>
            </section>

            <!-- Flashcards Section -->
            <section v-if="hasFlashcards && includeFlashcards" class="mt-7">
                <h3 class="mb-3 text-base font-bold tracking-tight text-slate-900">
                    Flashcards ({{ flashcards.length }})
                </h3>
                <div class="grid gap-3" :class="compactTwoColumns ? 'grid-cols-1 sm:grid-cols-2' : 'grid-cols-1'">
                    <article
                        v-for="(card, index) in flashcards"
                        :key="card.id"
                        class="print-card rounded-lg border border-slate-300 bg-white p-4"
                    >
                        <div class="flex items-center justify-between gap-2 text-[11px] font-semibold text-slate-500">
                            <span>Card {{ index + 1 }}</span>
                            <span v-if="card.source_citation" class="font-mono">{{ card.source_citation }}</span>
                        </div>

                        <div class="mt-1.5 text-sm font-semibold text-slate-900">
                            <MarkdownContent :content="card.front" size="sm" />
                        </div>

                        <div v-if="includeCardAnswers" class="mt-2.5 border-t border-slate-200 pt-2.5">
                            <p class="text-[10px] font-semibold tracking-wider text-slate-500 uppercase">Answer</p>
                            <div class="mt-1 text-sm text-slate-800">
                                <MarkdownContent :content="card.back" size="sm" />
                            </div>
                            <p v-if="card.hint" class="mt-2 text-xs text-slate-600">
                                <span class="font-semibold">Hint:</span> {{ card.hint }}
                            </p>
                            <div v-if="card.explanation" class="mt-2 rounded bg-slate-50 p-2 text-xs text-slate-700">
                                <span class="font-semibold">Notes:</span>
                                <MarkdownContent :content="card.explanation" size="xs" inline />
                            </div>
                        </div>
                        <div v-else class="mt-4 border-t border-dashed border-slate-300 pt-4 text-xs text-slate-400">
                            Write your answer here…
                        </div>
                    </article>
                </div>
            </section>

            <!-- Quiz Questions Section -->
            <section v-if="hasQuiz && includeQuiz" class="mt-8">
                <h3 class="mb-3 text-base font-bold tracking-tight text-slate-900">
                    Quiz Practice Sheet ({{ quiz_questions.length }})
                </h3>
                <div class="flex flex-col gap-4">
                    <article
                        v-for="(question, index) in quiz_questions"
                        :key="question.id"
                        class="print-question rounded-lg border border-slate-300 bg-white p-4"
                    >
                        <div class="flex items-center justify-between gap-2 text-[11px] text-slate-500">
                            <span class="font-semibold">
                                Question {{ index + 1 }} · {{ questionTypeLabel(question.question_type) }}
                            </span>
                            <span v-if="question.source_citation" class="font-mono">
                                {{ question.source_citation }}
                            </span>
                        </div>

                        <div class="mt-1.5 text-sm font-semibold text-slate-900">
                            <MarkdownContent :content="question.question" size="sm" />
                        </div>

                        <ul
                            v-if="question.options.length > 0"
                            class="mt-2.5 grid gap-1.5 text-xs text-slate-800 sm:grid-cols-2"
                        >
                            <li
                                v-for="(opt, optIndex) in question.options"
                                :key="optIndex"
                                class="flex items-start gap-2 rounded border border-slate-200 px-2.5 py-1.5"
                            >
                                <span class="font-mono font-semibold text-slate-600">
                                    {{ optionLetter(optIndex) }}.
                                </span>
                                <MarkdownContent :content="opt" size="xs" inline />
                            </li>
                        </ul>

                        <div
                            v-else-if="question.question_type === 'matching' && question.matching_pairs.length > 0"
                            class="mt-2.5 grid grid-cols-2 gap-2 text-xs"
                        >
                            <div class="rounded border border-slate-200 p-2">
                                <p class="mb-1 text-[10px] font-semibold text-slate-500 uppercase">Prompts</p>
                                <p v-for="(pair, pIdx) in question.matching_pairs" :key="`l-${pIdx}`" class="py-0.5">
                                    {{ pIdx + 1 }}. {{ pair.left }}
                                </p>
                            </div>
                            <div class="rounded border border-slate-200 p-2">
                                <p class="mb-1 text-[10px] font-semibold text-slate-500 uppercase">Matches</p>
                                <p v-for="(pair, pIdx) in question.matching_pairs" :key="`r-${pIdx}`" class="py-0.5">
                                    • {{ pair.right }}
                                </p>
                            </div>
                        </div>

                        <div
                            v-else-if="question.question_type === 'short_answer'"
                            class="mt-3 border-b border-slate-300 pb-4 text-xs text-slate-400"
                        >
                            Answer:
                        </div>

                        <div v-if="includeQuizKey" class="mt-3 rounded bg-slate-50 p-2.5 text-xs text-slate-700">
                            <p class="font-semibold text-slate-900">
                                Answer:
                                <template v-if="question.question_type === 'short_answer'">
                                    {{ (question.accepted_answers ?? []).join(' / ') }}
                                </template>
                                <template v-else-if="question.question_type === 'matching'">
                                    {{
                                        question.matching_pairs.map((pair) => `${pair.left} → ${pair.right}`).join('; ')
                                    }}
                                </template>
                                <template v-else>
                                    {{
                                        resolveCorrectIndices(question)
                                            .map((idx) => `${optionLetter(idx)} (${question.options[idx] ?? ''})`)
                                            .join(', ')
                                    }}
                                </template>
                            </p>
                            <div v-if="question.rationale" class="mt-1 text-slate-600">
                                <MarkdownContent :content="question.rationale" size="xs" inline />
                            </div>
                        </div>
                    </article>
                </div>
            </section>
        </main>
    </div>
</template>
