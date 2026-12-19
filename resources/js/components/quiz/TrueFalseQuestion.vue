<script setup lang="ts">
import { CheckCircle2, XCircle } from '@/components/icons';
import { computed } from 'vue';

import type { SessionQuizQuestion } from '@/lib/quiz';
import { resolveCorrectIndices } from '@/lib/quiz';

const props = defineProps<{
    question: SessionQuizQuestion;
    selectedIndex: number | undefined;
    isAnswered: boolean;
    hideFeedback?: boolean;
}>();

const emit = defineEmits<{
    select: [originalIndex: number];
}>();

const correctIndexSet = computed(() => new Set(resolveCorrectIndices(props.question)));
const showFeedback = computed(() => props.isAnswered && !props.hideFeedback);

function isCorrectOption(originalIndex: number): boolean {
    return correctIndexSet.value.has(originalIndex);
}

function keyHint(originalIndex: number): string {
    return originalIndex === 0 ? 'T' : 'F';
}

function cardClasses(originalIndex: number): string {
    if (!showFeedback.value) {
        if (originalIndex === props.selectedIndex) {
            return 'border-2 border-primary bg-accent-tint/60 text-foreground';
        }
        return 'border-border bg-card text-foreground hover:border-foreground hover:bg-accent/70 focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring';
    }
    if (isCorrectOption(originalIndex)) {
        return 'border-2 border-success-border bg-success-subtle text-foreground';
    }
    if (originalIndex === props.selectedIndex) {
        return 'border-2 border-danger-border bg-danger-subtle text-foreground';
    }
    return 'border-border/60 bg-muted/40 text-muted-foreground opacity-60';
}

function badgeClasses(originalIndex: number): string {
    if (!showFeedback.value) {
        if (originalIndex === props.selectedIndex) {
            return 'border-primary bg-primary text-primary-foreground';
        }
        return 'border-border bg-secondary text-foreground group-hover:border-foreground group-hover:bg-primary group-hover:text-primary-foreground';
    }
    if (isCorrectOption(originalIndex)) {
        return 'border-success bg-success text-success-foreground';
    }
    if (originalIndex === props.selectedIndex) {
        return 'border-destructive bg-destructive text-destructive-foreground';
    }
    return 'border-border bg-muted text-muted-foreground';
}
</script>

<template>
    <div class="grid grid-cols-2 gap-3 sm:gap-4">
        <button
            v-for="option in question.shuffledOptions"
            :key="option.originalIndex"
            type="button"
            :disabled="showFeedback"
            class="group flex min-h-20 w-full items-center justify-between gap-3 rounded-xl border px-3.5 py-3.5 text-left transition-all duration-150 outline-none enabled:active:scale-[0.99] sm:min-h-24 sm:gap-4 sm:px-5 sm:py-4"
            :class="cardClasses(option.originalIndex)"
            @click="emit('select', option.originalIndex)"
        >
            <div class="flex items-center gap-3.5">
                <span
                    class="inline-flex size-8 shrink-0 items-center justify-center rounded-lg border font-mono text-xs font-bold transition"
                    :class="badgeClasses(option.originalIndex)"
                >
                    {{ keyHint(option.originalIndex) }}
                </span>
                <span class="text-base font-semibold tracking-tight sm:text-lg">{{ option.text }}</span>
            </div>

            <CheckCircle2
                v-if="showFeedback && isCorrectOption(option.originalIndex)"
                animate-on-mount
                class="size-5 shrink-0 text-success"
            />
            <XCircle
                v-else-if="
                    showFeedback && option.originalIndex === selectedIndex && !isCorrectOption(option.originalIndex)
                "
                animate-on-mount
                class="size-5 shrink-0 text-destructive"
            />
        </button>
    </div>
</template>
