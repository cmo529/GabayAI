<script setup lang="ts">
import { CheckCircle2, RotateCcw, X, XCircle } from '@/components/icons';
import { computed } from 'vue';

import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { SessionQuizQuestion } from '@/lib/quiz';

const props = defineProps<{
    question: SessionQuizQuestion;
    draftMatches: Record<number, number>;
    activeLeftIndex: number | null;
    submittedMatches: number[] | undefined;
    isAnswered: boolean;
    hideFeedback?: boolean;
}>();

const emit = defineEmits<{
    selectLeft: [leftIndex: number];
    selectRight: [rightOriginalIndex: number];
    unmatchLeft: [leftIndex: number];
    clearAll: [];
}>();

const showFeedback = computed(() => props.isAnswered && !props.hideFeedback);

const totalPairs = computed(() => props.question.matching_pairs.length);
const matchedCount = computed(() => Object.keys(props.draftMatches).length);

const rightDisplayMeta = computed(() => {
    const map = new Map<number, { letter: string; text: string }>();
    props.question.shuffledRightItems.forEach((item, displayIdx) => {
        map.set(item.originalIndex, {
            letter: String.fromCharCode(65 + displayIdx),
            text: item.text,
        });
    });
    return map;
});

function pairedLeftForRight(rightOriginalIndex: number): number | null {
    for (const [leftStr, rightIdx] of Object.entries(props.draftMatches)) {
        if (rightIdx === rightOriginalIndex) {
            return Number(leftStr);
        }
    }
    return null;
}

const correctPairsCount = computed(() => {
    if (!props.submittedMatches) return 0;
    return props.question.matching_pairs.reduce(
        (acc, _pair, idx) => acc + (props.submittedMatches?.[idx] === idx ? 1 : 0),
        0,
    );
});

function submittedRightText(leftIdx: number): string {
    const chosenIdx = props.submittedMatches?.[leftIdx];
    if (chosenIdx === undefined) return 'Unmatched';
    return props.question.matching_pairs[chosenIdx]?.right ?? 'Unknown';
}
</script>

<template>
    <div class="flex flex-col gap-3.5">
        <!-- Instruction & Status Strip -->
        <div class="flex flex-wrap items-center justify-between gap-2">
            <p class="text-xs text-muted-foreground">
                {{
                    showFeedback
                        ? 'Review each matched pair below.'
                        : 'Select a prompt, then choose its matching answer.'
                }}
            </p>

            <div class="flex items-center gap-2">
                <Badge
                    v-if="!showFeedback"
                    :variant="matchedCount === totalPairs ? 'success' : 'secondary'"
                    class="font-mono text-[11px]"
                >
                    {{ matchedCount }} / {{ totalPairs }} matched
                </Badge>
                <Badge
                    v-else
                    :variant="correctPairsCount === totalPairs ? 'success' : 'warning'"
                    class="font-mono text-[11px]"
                >
                    {{ correctPairsCount }} / {{ totalPairs }} pairs correct
                </Badge>

                <Button
                    v-if="!showFeedback && matchedCount > 0"
                    type="button"
                    variant="ghost"
                    size="xs"
                    @click="emit('clearAll')"
                >
                    <RotateCcw class="size-3" />
                    Clear matches
                </Button>
            </div>
        </div>

        <!-- Interactive Matching Board (Before Submit) -->
        <div v-if="!showFeedback" class="grid grid-cols-1 gap-4 lg:grid-cols-2">
            <!-- Left Column: Prompts -->
            <div class="flex flex-col gap-2">
                <p class="text-[11px] font-semibold tracking-wider text-muted-foreground uppercase">Prompts</p>
                <div
                    v-for="(pair, leftIdx) in question.matching_pairs"
                    :key="leftIdx"
                    role="button"
                    tabindex="0"
                    class="flex flex-col gap-2 rounded-lg border px-3.5 py-3 text-left transition-all duration-150 outline-none active:scale-[0.99]"
                    :class="
                        activeLeftIndex === leftIdx
                            ? 'border-foreground bg-accent/70 ring-2 ring-ring/30'
                            : draftMatches[leftIdx] !== undefined
                              ? 'border-border bg-card hover:border-foreground/60'
                              : 'border-border bg-card/80 hover:border-foreground/60'
                    "
                    @click="emit('selectLeft', leftIdx)"
                    @keydown.enter.prevent="emit('selectLeft', leftIdx)"
                    @keydown.space.prevent="emit('selectLeft', leftIdx)"
                >
                    <div class="flex items-start gap-2.5">
                        <span
                            class="inline-flex size-6 shrink-0 items-center justify-center rounded border font-mono text-xs font-bold"
                            :class="
                                activeLeftIndex === leftIdx
                                    ? 'border-primary bg-primary text-primary-foreground'
                                    : 'border-border bg-secondary text-foreground'
                            "
                        >
                            {{ leftIdx + 1 }}
                        </span>
                        <span class="min-w-0 flex-1 text-sm font-medium leading-snug break-words text-foreground">{{
                            pair.left
                        }}</span>
                    </div>

                    <div
                        v-if="draftMatches[leftIdx] !== undefined"
                        class="ml-8 flex items-center justify-between gap-2 rounded-md border border-border bg-secondary/70 px-2.5 py-1.5 text-xs"
                    >
                        <span class="min-w-0 flex-1 truncate text-foreground">
                            <span class="font-mono font-bold">
                                {{ rightDisplayMeta.get(draftMatches[leftIdx])?.letter }}.
                            </span>
                            {{ rightDisplayMeta.get(draftMatches[leftIdx])?.text }}
                        </span>
                        <button
                            type="button"
                            class="inline-flex size-7 shrink-0 items-center justify-center rounded text-muted-foreground transition hover:bg-background hover:text-foreground sm:size-5"
                            :aria-label="`Unmatch item ${leftIdx + 1}`"
                            @click.stop="emit('unmatchLeft', leftIdx)"
                        >
                            <X class="size-3.5" />
                        </button>
                    </div>
                    <p v-else class="ml-8 text-xs text-muted-foreground">
                        {{ activeLeftIndex === leftIdx ? 'Choose a matching answer' : 'Tap to select' }}
                    </p>
                </div>
            </div>

            <!-- Right Column: Shuffled Choices -->
            <div class="flex flex-col gap-2">
                <p class="text-[11px] font-semibold tracking-wider text-muted-foreground uppercase">Answers</p>
                <button
                    v-for="(item, displayIdx) in question.shuffledRightItems"
                    :key="item.originalIndex"
                    type="button"
                    class="group flex min-h-13 w-full items-start justify-between gap-3 rounded-lg border px-3.5 py-3 text-left text-sm transition-all duration-150 outline-none active:scale-[0.99]"
                    :class="
                        pairedLeftForRight(item.originalIndex) !== null
                            ? 'border-border/70 bg-muted/50 text-muted-foreground hover:border-foreground/60 hover:text-foreground'
                            : 'border-border bg-card text-foreground hover:border-foreground hover:bg-accent/70 focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring'
                    "
                    @click="emit('selectRight', item.originalIndex)"
                >
                    <div class="flex min-w-0 items-start gap-2.5">
                        <span
                            class="inline-flex size-6 shrink-0 items-center justify-center rounded border font-mono text-xs font-bold transition"
                            :class="
                                pairedLeftForRight(item.originalIndex) !== null
                                    ? 'border-border bg-muted text-muted-foreground'
                                    : 'border-border bg-secondary text-foreground group-hover:border-foreground group-hover:bg-primary group-hover:text-primary-foreground'
                            "
                        >
                            {{ String.fromCharCode(65 + displayIdx) }}
                        </span>
                        <span class="min-w-0 leading-snug break-words">{{ item.text }}</span>
                    </div>

                    <Badge
                        v-if="pairedLeftForRight(item.originalIndex) !== null"
                        variant="secondary"
                        class="shrink-0 font-mono text-[11px]"
                    >
                        #{{ (pairedLeftForRight(item.originalIndex) ?? 0) + 1 }}
                    </Badge>
                </button>
            </div>
        </div>

        <!-- Post-Submit Pair-by-Pair Verification -->
        <div v-else class="flex flex-col gap-2.5">
            <div
                v-for="(pair, leftIdx) in question.matching_pairs"
                :key="leftIdx"
                class="flex flex-col gap-1.5 rounded-lg border px-4 py-3 text-sm"
                :class="
                    submittedMatches?.[leftIdx] === leftIdx
                        ? 'border-2 border-success-border bg-success-subtle'
                        : 'border-2 border-danger-border bg-danger-subtle'
                "
            >
                <div class="flex items-start justify-between gap-3">
                    <div class="flex min-w-0 items-start gap-2.5">
                        <span
                            class="inline-flex size-6 shrink-0 items-center justify-center rounded border font-mono text-xs font-bold"
                            :class="
                                submittedMatches?.[leftIdx] === leftIdx
                                    ? 'border-success bg-success text-success-foreground'
                                    : 'border-destructive bg-destructive text-destructive-foreground'
                            "
                        >
                            {{ leftIdx + 1 }}
                        </span>
                        <span class="min-w-0 font-semibold break-words text-foreground">{{ pair.left }}</span>
                    </div>
                    <CheckCircle2
                        v-if="submittedMatches?.[leftIdx] === leftIdx"
                        animate-on-mount
                        class="mt-0.5 size-4 shrink-0 text-success"
                    />
                    <XCircle v-else animate-on-mount class="mt-0.5 size-4 shrink-0 text-destructive" />
                </div>

                <div class="ml-8 flex flex-col gap-1 text-xs">
                    <p
                        :class="[
                            'break-words',
                            submittedMatches?.[leftIdx] === leftIdx ? 'text-foreground' : 'text-destructive',
                        ]"
                    >
                        Your match: <span class="font-medium">{{ submittedRightText(leftIdx) }}</span>
                    </p>
                    <p v-if="submittedMatches?.[leftIdx] !== leftIdx" class="break-words text-foreground">
                        Correct match: <span class="font-semibold text-success">{{ pair.right }}</span>
                    </p>
                </div>
            </div>
        </div>
    </div>
</template>
