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

function optionCardClasses(originalIndex: number): string {
    if (!showFeedback.value) {
        if (originalIndex === props.selectedIndex) {
            return 'border-2 border-primary bg-accent-tint/60 text-foreground font-medium';
        }
        return 'border-border bg-card text-foreground hover:border-foreground hover:bg-accent/70 focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring';
    }
    if (isCorrectOption(originalIndex)) {
        return 'border-2 border-success-border bg-success-subtle text-foreground font-medium';
    }
    if (originalIndex === props.selectedIndex) {
        return 'border-2 border-danger-border bg-danger-subtle text-foreground font-medium';
    }
    return 'border-border/60 bg-muted/40 text-muted-foreground opacity-60';
}

function optionKeyClasses(originalIndex: number): string {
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
    <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
        <button
            v-for="(option, displayIndex) in question.shuffledOptions"
            :key="option.originalIndex"
            type="button"
            :disabled="showFeedback"
            class="group flex min-h-14 w-full items-start gap-3.5 rounded-lg border px-3.5 py-3 text-left text-sm leading-relaxed transition-all duration-150 outline-none enabled:active:scale-[0.99] sm:min-h-16 sm:px-4 sm:py-3.5 sm:text-[15px]"
            :class="optionCardClasses(option.originalIndex)"
            @click="emit('select', option.originalIndex)"
        >
            <span
                class="mt-0.5 inline-flex size-7 shrink-0 items-center justify-center rounded-md border font-mono text-xs font-bold transition"
                :class="optionKeyClasses(option.originalIndex)"
            >
                {{ String.fromCharCode(65 + displayIndex) }}
            </span>
            <span class="min-w-0 flex-1 pt-0.5 break-words">{{ option.text }}</span>
            <CheckCircle2
                v-if="showFeedback && isCorrectOption(option.originalIndex)"
                animate-on-mount
                class="mt-1 size-4 shrink-0 text-success"
            />
            <XCircle
                v-else-if="
                    showFeedback && option.originalIndex === selectedIndex && !isCorrectOption(option.originalIndex)
                "
                animate-on-mount
                class="mt-1 size-4 shrink-0 text-destructive"
            />
        </button>
    </div>
</template>
