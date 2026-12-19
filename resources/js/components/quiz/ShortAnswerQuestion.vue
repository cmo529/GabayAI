<script setup lang="ts">
import { CheckCircle2, Loader2, Sparkles, XCircle } from '@/components/icons';
import { computed, ref, watch } from 'vue';

import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import type { QuizAnswer, SessionQuizQuestion } from '@/lib/quiz';
import { isAnswerCorrect, resolveShortAnswerAccepted } from '@/lib/quiz';

const props = defineProps<{
    question: SessionQuizQuestion;
    answer: QuizAnswer | undefined;
    isAnswered: boolean;
    hideFeedback?: boolean;
    gradingAi?: boolean;
}>();

const emit = defineEmits<{
    submit: [text: string];
    gradeWithAi: [];
}>();

const draftText = ref(props.answer?.kind === 'short_answer' ? props.answer.text : '');

watch(
    () => [props.question.id, props.answer] as const,
    () => {
        if (props.answer?.kind === 'short_answer') {
            draftText.value = props.answer.text;
        } else {
            draftText.value = '';
        }
    },
);

const showFeedback = computed(() => props.isAnswered && !props.hideFeedback);
const shortAnswerState = computed(() => (props.answer?.kind === 'short_answer' ? props.answer : null));
const isCorrect = computed(() => isAnswerCorrect(props.question, props.answer));
const acceptedAnswers = computed(() => resolveShortAnswerAccepted(props.question));
const canSubmit = computed(() => draftText.value.trim().length > 0 && !showFeedback.value);

function handleSubmit(): void {
    const trimmed = draftText.value.trim();
    if (!trimmed || showFeedback.value) {
        return;
    }
    emit('submit', trimmed);
}
</script>

<template>
    <div class="flex flex-col gap-3">
        <form class="flex flex-col gap-2 sm:flex-row sm:items-center" @submit.prevent="handleSubmit">
            <Input
                v-model="draftText"
                type="text"
                :disabled="showFeedback"
                placeholder="Type your answer..."
                class="h-11 flex-1 text-sm sm:text-base"
                :aria-label="`Answer for ${question.question}`"
            />
            <Button type="submit" :disabled="!canSubmit" class="h-11 shrink-0 sm:px-5">
                {{ hideFeedback ? (isAnswered ? 'Update Answer' : 'Save Answer') : 'Check Answer' }}
            </Button>
        </form>

        <p v-if="!showFeedback" class="text-xs text-muted-foreground">
            Press <kbd class="rounded border border-border bg-muted px-1.5 py-0.5 font-mono text-[10px]">Enter</kbd> to
            {{ hideFeedback ? 'save your response' : 'check your answer' }}. Minor typos and capitalization are
            tolerated.
        </p>

        <div
            v-if="showFeedback"
            class="flex flex-col gap-2.5 rounded-lg border p-3.5 text-sm"
            :class="
                isCorrect
                    ? 'border-success-border bg-success-subtle text-foreground'
                    : 'border-danger-border bg-danger-subtle text-foreground'
            "
        >
            <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex items-center gap-2 font-semibold">
                    <CheckCircle2 v-if="isCorrect" animate-on-mount class="size-4 shrink-0 text-success" />
                    <XCircle v-else animate-on-mount class="size-4 shrink-0 text-destructive" />
                    <span>{{ isCorrect ? 'Correct!' : 'Not quite an exact match' }}</span>
                    <Badge
                        v-if="shortAnswerState?.gradedBy === 'ai'"
                        variant="secondary"
                        class="gap-1 text-[10px] font-medium"
                    >
                        <Sparkles class="size-3 text-brand-spark" />
                        AI Semantic Grade
                    </Badge>
                </div>

                <Button
                    v-if="!isCorrect && shortAnswerState?.gradedBy !== 'ai'"
                    type="button"
                    variant="outline"
                    size="xs"
                    class="bg-card"
                    :disabled="gradingAi"
                    @click="emit('gradeWithAi')"
                >
                    <Loader2 v-if="gradingAi" class="animate-spin" />
                    <Sparkles v-else class="text-brand-spark" />
                    {{ gradingAi ? 'Checking Meaning…' : 'Check Meaning with AI' }}
                </Button>
            </div>

            <p v-if="shortAnswerState?.aiFeedback" class="text-xs leading-relaxed text-foreground/90">
                {{ shortAnswerState.aiFeedback }}
            </p>

            <div v-if="acceptedAnswers.length > 0" class="flex flex-wrap items-center gap-1.5 text-xs">
                <span class="font-medium text-muted-foreground">Accepted answers:</span>
                <Badge v-for="(accepted, idx) in acceptedAnswers" :key="idx" variant="secondary" class="font-normal">
                    {{ accepted }}
                </Badge>
            </div>
        </div>
    </div>
</template>
