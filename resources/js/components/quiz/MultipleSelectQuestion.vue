<script setup lang="ts">
import { Check, CheckCircle2, XCircle } from '@/components/icons';
import { computed } from 'vue';

import { Badge } from '@/components/ui/badge';
import type { SessionQuizQuestion } from '@/lib/quiz';
import { resolveCorrectIndices } from '@/lib/quiz';

const props = defineProps<{
    question: SessionQuizQuestion;
    draftSelection: number[];
    submittedIndices: number[] | undefined;
    isAnswered: boolean;
    hideFeedback?: boolean;
}>();

const emit = defineEmits<{
    toggle: [originalIndex: number];
}>();

const showFeedback = computed(() => props.isAnswered && !props.hideFeedback);
const correctIndices = computed(() => resolveCorrectIndices(props.question));
const activeSelection = computed(() => (showFeedback.value ? (props.submittedIndices ?? []) : props.draftSelection));

function isSelected(originalIndex: number): boolean {
    return activeSelection.value.includes(originalIndex);
}

function isCorrectOption(originalIndex: number): boolean {
    return correctIndices.value.includes(originalIndex);
}

function cardClasses(originalIndex: number): string {
    const selected = isSelected(originalIndex);
    const correct = isCorrectOption(originalIndex);

    if (!showFeedback.value) {
        return selected
            ? 'border-foreground bg-accent/80 text-foreground font-medium shadow-2xs'
            : 'border-border bg-card text-foreground hover:border-foreground/70 hover:bg-accent/50 focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring';
    }

    if (correct && selected) {
        return 'border-success-border bg-success-subtle text-foreground font-medium';
    }
    if (correct && !selected) {
        return 'border-dashed border-warning-border bg-warning-subtle text-foreground font-medium';
    }
    if (!correct && selected) {
        return 'border-danger-border bg-danger-subtle text-foreground font-medium';
    }
    return 'border-border/60 bg-muted/40 text-muted-foreground opacity-60';
}

function keyBadgeClasses(originalIndex: number): string {
    const selected = isSelected(originalIndex);
    const correct = isCorrectOption(originalIndex);

    if (!showFeedback.value) {
        return selected
            ? 'border-primary bg-primary text-primary-foreground'
            : 'border-border bg-secondary text-foreground group-hover:border-foreground group-hover:bg-primary group-hover:text-primary-foreground';
    }

    if (correct && selected) {
        return 'border-success bg-success text-success-foreground';
    }
    if (correct && !selected) {
        return 'border-warning bg-warning text-warning-foreground';
    }
    if (!correct && selected) {
        return 'border-destructive bg-destructive text-destructive-foreground';
    }
    return 'border-border bg-muted text-muted-foreground';
}

function checkboxClasses(originalIndex: number): string {
    const selected = isSelected(originalIndex);

    return selected
        ? 'border-primary bg-primary text-primary-foreground'
        : 'border-border bg-background text-transparent group-hover:border-foreground/60';
}
</script>

<template>
    <div class="flex flex-col gap-3">
        <div class="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
            <span>Select {{ correctIndices.length }} answers</span>
            <Badge
                :variant="activeSelection.length === correctIndices.length ? 'default' : 'secondary'"
                class="font-mono text-[11px]"
            >
                {{ activeSelection.length }} / {{ correctIndices.length }} selected
            </Badge>
        </div>

        <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
            <button
                v-for="(option, displayIndex) in question.shuffledOptions"
                :key="option.originalIndex"
                type="button"
                role="checkbox"
                :aria-checked="isSelected(option.originalIndex)"
                :disabled="showFeedback"
                class="group flex min-h-14 w-full items-start gap-3.5 rounded-lg border-2 px-3.5 py-3 text-left text-sm leading-relaxed transition-all duration-150 outline-none enabled:active:scale-[0.99] sm:min-h-16 sm:px-4 sm:py-3.5 sm:text-[15px]"
                :class="cardClasses(option.originalIndex)"
                @click="emit('toggle', option.originalIndex)"
            >
                <span
                    class="mt-0.5 inline-flex size-7 shrink-0 items-center justify-center rounded-md border font-mono text-xs font-bold transition"
                    :class="keyBadgeClasses(option.originalIndex)"
                >
                    {{ String.fromCharCode(65 + displayIndex) }}
                </span>

                <span class="min-w-0 flex-1 pt-0.5 break-words">{{ option.text }}</span>

                <span class="mt-1 shrink-0">
                    <span
                        v-if="!showFeedback"
                        class="inline-flex size-5 items-center justify-center rounded border transition"
                        :class="checkboxClasses(option.originalIndex)"
                    >
                        <Check class="size-3.5 stroke-[2.5]" />
                    </span>
                    <CheckCircle2
                        v-else-if="isCorrectOption(option.originalIndex) && isSelected(option.originalIndex)"
                        animate-on-mount
                        class="size-4.5 text-success"
                    />
                    <Badge
                        v-else-if="isCorrectOption(option.originalIndex) && !isSelected(option.originalIndex)"
                        variant="warning"
                        class="text-[11px]"
                    >
                        Missed
                    </Badge>
                    <XCircle
                        v-else-if="!isCorrectOption(option.originalIndex) && isSelected(option.originalIndex)"
                        animate-on-mount
                        class="size-4.5 text-destructive"
                    />
                </span>
            </button>
        </div>
    </div>
</template>
