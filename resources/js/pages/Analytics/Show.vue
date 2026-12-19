<script setup lang="ts">
import { Head, Link } from '@inertiajs/vue3';
import {
    AlertTriangle,
    ArrowLeft,
    BarChart3,
    BookOpen,
    CheckCircle2,
    Flame,
    HelpCircle,
    Layers,
    TrendingUp,
} from '@/components/icons';
import { computed, ref } from 'vue';

import MarkdownContent from '@/components/MarkdownContent.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { type HeatmapCell, buildHeatmapWeeks, buildTrendPolylinePoints } from '@/lib/analytics';
import type { AnalyticsSummary, DailyActivityPoint, DailyReviewBar, LeechCard, QuizTrendPoint } from '@/types/gabay';

const props = defineProps<{
    summary: AnalyticsSummary;
    heatmap: DailyActivityPoint[];
    daily_reviews: DailyReviewBar[];
    quiz_trend: QuizTrendPoint[];
    leeches: LeechCard[];
}>();

const heatmapWeeks = computed(() => buildHeatmapWeeks(props.heatmap));
const hoveredCell = ref<HeatmapCell | null>(null);
const hoveredBar = ref<DailyReviewBar | null>(null);
const activeTrendIndex = ref<number | null>(props.quiz_trend.length > 0 ? props.quiz_trend.length - 1 : null);

const maxDailyBar = computed(() => {
    const peak = props.daily_reviews.reduce((max, bar) => (bar.total > max ? bar.total : max), 0);
    return Math.max(peak, 4);
});

const dailyBarWidth = 600;
const dailyBarHeight = 168;
const dailyBarPaddingX = 16;
const dailyBarPaddingY = 14;

const barLayouts = computed(() => {
    const count = props.daily_reviews.length;
    if (count === 0) return [];
    const usableW = dailyBarWidth - dailyBarPaddingX * 2;
    const usableH = dailyBarHeight - dailyBarPaddingY * 2;
    const slotW = usableW / count;
    const rectW = Math.max(4, Math.min(14, slotW - 3));

    return props.daily_reviews.map((bar, index) => {
        const totalH = (bar.total / maxDailyBar.value) * usableH;
        const retainedH = (bar.retained / maxDailyBar.value) * usableH;
        const againH = Math.max(0, totalH - retainedH);
        const x = dailyBarPaddingX + index * slotW + (slotW - rectW) / 2;
        const retainedY = dailyBarHeight - dailyBarPaddingY - retainedH;
        const againY = retainedY - againH;

        return {
            bar,
            x,
            rectW,
            retainedY,
            retainedH,
            againY,
            againH,
        };
    });
});

const trendWidth = 600;
const trendHeight = 168;
const trendPadding = 18;

const trendPoints = computed(() =>
    buildTrendPolylinePoints(
        props.quiz_trend.map((pt) => pt.score_percent),
        trendWidth,
        trendHeight,
        trendPadding,
    ),
);

const trendPolylineAttr = computed(() => trendPoints.value.map((pt) => `${pt.x},${pt.y}`).join(' '));

const trendAreaPath = computed(() => {
    if (trendPoints.value.length < 2) return '';
    const baselineY = trendHeight - trendPadding;
    const first = trendPoints.value[0];
    const last = trendPoints.value[trendPoints.value.length - 1];
    const segments = trendPoints.value.map((pt) => `L ${pt.x} ${pt.y}`).join(' ');
    return `M ${first.x} ${baselineY} ${segments} L ${last.x} ${baselineY} Z`;
});

const activeTrendItem = computed(() => {
    if (activeTrendIndex.value === null) return null;
    return props.quiz_trend[activeTrendIndex.value] ?? null;
});

function heatmapCellClass(level: HeatmapCell['level']): string {
    switch (level) {
        case 0:
            return 'bg-muted/70';
        case 1:
            return 'bg-primary/25';
        case 2:
            return 'bg-primary/45';
        case 3:
            return 'bg-primary/70';
        case 4:
            return 'bg-primary';
    }
}

function formatShortDate(iso: string): string {
    const date = new Date(iso.length === 10 ? `${iso}T00:00:00Z` : iso);
    if (Number.isNaN(date.getTime())) return iso;
    return date.toLocaleDateString(undefined, {
        month: 'short',
        day: 'numeric',
        timeZone: iso.length === 10 ? 'UTC' : undefined,
    });
}
</script>

<template>
    <Head title="Study Analytics" />
    <div class="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
            <Link
                href="/dashboard"
                prefetch
                class="inline-flex items-center gap-1 text-xs font-medium text-muted-foreground hover:text-foreground"
            >
                <ArrowLeft class="size-3.5" />
                Back to Decks
            </Link>
            <h1 class="mt-1 text-2xl font-bold tracking-tight text-foreground">Study Analytics</h1>
            <p class="mt-0.5 text-sm text-muted-foreground">
                Track your daily consistency, flashcard retention, quiz score progression, and troublesome cards.
            </p>
        </div>

        <div class="flex flex-wrap items-center gap-2">
            <Button as-child variant="outline" size="sm">
                <Link href="/study/due" prefetch>
                    <BookOpen />
                    Study Due Cards
                </Link>
            </Button>
            <Button as-child size="sm">
                <Link href="/study/due?mode=hard" prefetch>
                    <AlertTriangle />
                    Drill Hard Cards
                </Link>
            </Button>
        </div>
    </div>

    <!-- KPI Summary Row -->
    <section class="mt-5 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <Card class="gap-1 py-4 shadow-xs">
            <CardContent class="flex items-center justify-between gap-3 px-5">
                <div>
                    <p class="text-xs font-medium text-muted-foreground">Daily Streak</p>
                    <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-foreground">
                        {{ props.summary.current_streak }}
                        <span class="text-sm font-normal text-muted-foreground">
                            {{ props.summary.current_streak === 1 ? 'day' : 'days' }}
                        </span>
                    </p>
                    <p class="mt-0.5 text-[11px] text-muted-foreground">
                        Longest: {{ props.summary.longest_streak }}
                        {{ props.summary.longest_streak === 1 ? 'day' : 'days' }}
                    </p>
                </div>
                <div
                    class="flex size-10 items-center justify-center rounded-xl border border-warning-border bg-warning-subtle text-warning"
                >
                    <Flame class="size-4" />
                </div>
            </CardContent>
        </Card>

        <Card class="gap-1 py-4 shadow-xs">
            <CardContent class="flex items-center justify-between gap-3 px-5">
                <div>
                    <p class="text-xs font-medium text-muted-foreground">Retention Rate (30d)</p>
                    <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-success">
                        {{ props.summary.retention_rate_30d.toFixed(1) }}%
                    </p>
                    <p class="mt-0.5 text-[11px] text-muted-foreground">
                        All-time: {{ props.summary.retention_rate_all.toFixed(1) }}%
                    </p>
                </div>
                <div
                    class="flex size-10 items-center justify-center rounded-xl border border-success-border bg-success-subtle text-success"
                >
                    <CheckCircle2 class="size-4" />
                </div>
            </CardContent>
        </Card>

        <Card class="gap-1 py-4 shadow-xs">
            <CardContent class="flex items-center justify-between gap-3 px-5">
                <div>
                    <p class="text-xs font-medium text-muted-foreground">Reviews (30d)</p>
                    <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-foreground">
                        {{ props.summary.reviews_30d }}
                    </p>
                    <p class="mt-0.5 text-[11px] text-muted-foreground">
                        Today: {{ props.summary.reviewed_today }} · All-time: {{ props.summary.total_reviews }}
                    </p>
                </div>
                <div
                    class="flex size-10 items-center justify-center rounded-xl border border-accent-border bg-accent-tint text-primary"
                >
                    <BarChart3 class="size-4" />
                </div>
            </CardContent>
        </Card>

        <Card class="gap-1 py-4 shadow-xs">
            <CardContent class="flex items-center justify-between gap-3 px-5">
                <div>
                    <p class="text-xs font-medium text-muted-foreground">Quiz Average</p>
                    <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-foreground">
                        {{ props.summary.total_quizzes > 0 ? `${props.summary.average_quiz_score.toFixed(1)}%` : '—' }}
                    </p>
                    <p class="mt-0.5 text-[11px] text-muted-foreground">
                        {{ props.summary.total_quizzes }}
                        {{ props.summary.total_quizzes === 1 ? 'quiz completed' : 'quizzes completed' }}
                    </p>
                </div>
                <div
                    class="flex size-10 items-center justify-center rounded-xl border border-border bg-secondary text-foreground"
                >
                    <TrendingUp class="size-4" />
                </div>
            </CardContent>
        </Card>
    </section>

    <!-- Activity Heatmap -->
    <Card class="mt-5 gap-3 py-5 shadow-xs">
        <CardHeader class="flex flex-col justify-between gap-2 px-5 sm:flex-row sm:items-center">
            <div>
                <CardTitle class="text-base">Review Activity (Last 26 Weeks)</CardTitle>
                <CardDescription>Daily flashcard reviews across all of your decks.</CardDescription>
            </div>
            <div class="flex items-center gap-3 text-xs text-muted-foreground">
                <span v-if="hoveredCell && !hoveredCell.isPadding" class="font-mono text-foreground">
                    {{ formatShortDate(hoveredCell.date) }} · {{ hoveredCell.count }}
                    {{ hoveredCell.count === 1 ? 'review' : 'reviews' }}
                </span>
                <div class="flex items-center gap-1">
                    <span class="text-[11px]">Less</span>
                    <span class="size-2.5 rounded-[2px] bg-muted/70" />
                    <span class="size-2.5 rounded-[2px] bg-primary/25" />
                    <span class="size-2.5 rounded-[2px] bg-primary/45" />
                    <span class="size-2.5 rounded-[2px] bg-primary/70" />
                    <span class="size-2.5 rounded-[2px] bg-primary" />
                    <span class="text-[11px]">More</span>
                </div>
            </div>
        </CardHeader>
        <CardContent class="overflow-x-auto px-5">
            <div class="inline-flex min-w-full flex-col gap-1.5">
                <div class="flex items-center gap-1 pl-7 text-[10px] text-muted-foreground">
                    <div
                        v-for="week in heatmapWeeks"
                        :key="`m-${week.weekIndex}`"
                        class="w-3.5 shrink-0 whitespace-nowrap"
                    >
                        {{ week.monthLabel ?? '' }}
                    </div>
                </div>
                <div class="flex items-start gap-2">
                    <div class="grid grid-rows-7 gap-1 pt-0.5 text-[10px] leading-3 text-muted-foreground select-none">
                        <span>&nbsp;</span>
                        <span>Mon</span>
                        <span>&nbsp;</span>
                        <span>Wed</span>
                        <span>&nbsp;</span>
                        <span>Fri</span>
                        <span>&nbsp;</span>
                    </div>
                    <div class="flex gap-1">
                        <div v-for="week in heatmapWeeks" :key="week.weekIndex" class="grid grid-rows-7 gap-1">
                            <template v-for="(cell, cellIdx) in week.cells" :key="`${week.weekIndex}-${cellIdx}`">
                                <span v-if="cell.isPadding" class="size-3.5 rounded-[3px] bg-transparent" />
                                <button
                                    v-else
                                    type="button"
                                    class="size-3.5 rounded-[3px] transition-transform hover:scale-125 focus:ring-1 focus:ring-ring focus:outline-none"
                                    :class="heatmapCellClass(cell.level)"
                                    :aria-label="`${cell.date}: ${cell.count} reviews`"
                                    :title="`${cell.date}: ${cell.count} reviews`"
                                    @mouseenter="hoveredCell = cell"
                                    @focus="hoveredCell = cell"
                                />
                            </template>
                        </div>
                    </div>
                </div>
            </div>
        </CardContent>
    </Card>

    <!-- Charts Row: Reviews per Day + Quiz Score Trend -->
    <section class="mt-5 grid grid-cols-1 gap-4 lg:grid-cols-2">
        <Card class="gap-3 py-5 shadow-xs">
            <CardHeader class="flex flex-col justify-between gap-2 px-5 sm:flex-row sm:items-center">
                <div>
                    <CardTitle class="text-base">Reviews per Day (30d)</CardTitle>
                    <CardDescription>Retained reviews vs. lapses (Again).</CardDescription>
                </div>
                <div class="flex items-center gap-3 text-[11px] text-muted-foreground">
                    <span class="inline-flex items-center gap-1">
                        <span class="size-2.5 rounded-xs bg-primary" />
                        Retained
                    </span>
                    <span class="inline-flex items-center gap-1">
                        <span class="size-2.5 rounded-xs bg-destructive/75" />
                        Again
                    </span>
                </div>
            </CardHeader>
            <CardContent class="px-5">
                <div v-if="props.summary.reviews_30d === 0" class="py-12 text-center text-xs text-muted-foreground">
                    Complete a few flashcard reviews to see your daily review volume here.
                </div>
                <template v-else>
                    <svg
                        :viewBox="`0 0 ${dailyBarWidth} ${dailyBarHeight}`"
                        class="h-44 w-full overflow-visible"
                        role="img"
                        aria-label="Daily flashcard reviews over the last 30 days"
                    >
                        <line
                            :x1="dailyBarPaddingX"
                            :x2="dailyBarWidth - dailyBarPaddingX"
                            :y1="dailyBarHeight - dailyBarPaddingY"
                            :y2="dailyBarHeight - dailyBarPaddingY"
                            class="stroke-border"
                            stroke-width="1"
                        />
                        <line
                            :x1="dailyBarPaddingX"
                            :x2="dailyBarWidth - dailyBarPaddingX"
                            :y1="dailyBarPaddingY + (dailyBarHeight - dailyBarPaddingY * 2) / 2"
                            :y2="dailyBarPaddingY + (dailyBarHeight - dailyBarPaddingY * 2) / 2"
                            class="stroke-border/60"
                            stroke-dasharray="3 3"
                            stroke-width="1"
                        />
                        <g v-for="item in barLayouts" :key="item.bar.date">
                            <rect
                                v-if="item.retainedH > 0"
                                :x="item.x"
                                :y="item.retainedY"
                                :width="item.rectW"
                                :height="item.retainedH"
                                rx="2"
                                class="fill-primary transition-opacity hover:opacity-85"
                                @mouseenter="hoveredBar = item.bar"
                            />
                            <rect
                                v-if="item.againH > 0"
                                :x="item.x"
                                :y="item.againY"
                                :width="item.rectW"
                                :height="item.againH"
                                rx="2"
                                class="fill-destructive/75 transition-opacity hover:opacity-85"
                                @mouseenter="hoveredBar = item.bar"
                            />
                        </g>
                    </svg>
                    <div class="mt-2 flex items-center justify-between text-[11px] text-muted-foreground">
                        <span>{{ formatShortDate(props.daily_reviews[0]?.date ?? '') }}</span>
                        <span v-if="hoveredBar" class="font-mono text-foreground">
                            {{ formatShortDate(hoveredBar.date) }}: {{ hoveredBar.total }} total ({{
                                hoveredBar.retained
                            }}
                            retained, {{ hoveredBar.again }} again)
                        </span>
                        <span>{{
                            formatShortDate(props.daily_reviews[props.daily_reviews.length - 1]?.date ?? '')
                        }}</span>
                    </div>
                </template>
            </CardContent>
        </Card>

        <Card class="gap-3 py-5 shadow-xs">
            <CardHeader class="flex flex-col justify-between gap-2 px-5 sm:flex-row sm:items-center">
                <div>
                    <CardTitle class="text-base">Quiz Score Trend</CardTitle>
                    <CardDescription>Latest {{ props.quiz_trend.length }} quiz sessions.</CardDescription>
                </div>
                <Badge v-if="activeTrendItem" variant="secondary" class="max-w-52 truncate font-mono text-[11px]">
                    {{ activeTrendItem.score_percent }}% · {{ activeTrendItem.deck_title }}
                </Badge>
            </CardHeader>
            <CardContent class="px-5">
                <div v-if="props.quiz_trend.length === 0" class="py-12 text-center text-xs text-muted-foreground">
                    Take a quiz on any deck to track your score progression over time.
                </div>
                <template v-else>
                    <svg
                        :viewBox="`0 0 ${trendWidth} ${trendHeight}`"
                        class="h-44 w-full overflow-visible"
                        role="img"
                        aria-label="Quiz score percentage trend"
                    >
                        <line
                            v-for="threshold in [50, 80]"
                            :key="threshold"
                            :x1="trendPadding"
                            :x2="trendWidth - trendPadding"
                            :y1="trendPadding + ((100 - threshold) / 100) * (trendHeight - trendPadding * 2)"
                            :y2="trendPadding + ((100 - threshold) / 100) * (trendHeight - trendPadding * 2)"
                            class="stroke-border"
                            stroke-dasharray="4 4"
                            stroke-width="1"
                        />
                        <path v-if="trendAreaPath" :d="trendAreaPath" class="fill-primary/15" />
                        <polyline
                            v-if="trendPoints.length >= 2"
                            :points="trendPolylineAttr"
                            fill="none"
                            class="stroke-primary"
                            stroke-width="2.5"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                        />
                        <circle
                            v-for="(pt, idx) in trendPoints"
                            :key="props.quiz_trend[idx]?.id ?? idx"
                            :cx="pt.x"
                            :cy="pt.y"
                            :r="activeTrendIndex === idx ? 5.5 : 4"
                            class="cursor-pointer fill-primary stroke-card transition-all"
                            stroke-width="2"
                            @mouseenter="activeTrendIndex = idx"
                            @click="activeTrendIndex = idx"
                        />
                    </svg>
                    <div
                        v-if="activeTrendItem"
                        class="mt-2 flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted-foreground"
                    >
                        <Link
                            :href="`/decks/${activeTrendItem.deck_id}`"
                            class="font-medium text-foreground hover:text-primary"
                        >
                            {{ activeTrendItem.deck_title }}
                        </Link>
                        <span class="font-mono">
                            {{ activeTrendItem.correct_count }}/{{ activeTrendItem.total_questions }} ({{
                                activeTrendItem.score_percent
                            }}%) · {{ formatShortDate(activeTrendItem.completed_at) }}
                        </span>
                    </div>
                </template>
            </CardContent>
        </Card>
    </section>

    <!-- Leech Cards -->
    <Card class="mt-5 gap-3 py-5 shadow-xs">
        <CardHeader class="flex flex-col justify-between gap-2 px-5 sm:flex-row sm:items-center">
            <div>
                <CardTitle class="flex items-center gap-2 text-base">
                    <AlertTriangle class="size-4 text-warning" />
                    Most-Missed Cards (Leeches)
                </CardTitle>
                <CardDescription>
                    Flashcards marked "Again" two or more times across your active decks.
                </CardDescription>
            </div>
            <Badge variant="outline" class="w-fit font-mono text-xs">{{ props.leeches.length }}</Badge>
        </CardHeader>
        <CardContent class="px-5">
            <div v-if="props.leeches.length === 0" class="py-8 text-center text-sm text-muted-foreground">
                No leech cards detected yet. Cards you miss repeatedly will appear here for focused review.
            </div>
            <div v-else class="flex flex-col divide-y divide-border rounded-lg border border-border">
                <div
                    v-for="leech in props.leeches"
                    :key="leech.flashcard_id"
                    class="flex flex-col justify-between gap-3 p-3.5 sm:flex-row sm:items-center"
                >
                    <div class="min-w-0 flex-1 space-y-1">
                        <div class="flex flex-wrap items-center gap-2">
                            <Link
                                :href="`/decks/${leech.deck_id}`"
                                class="inline-flex items-center gap-1 text-xs font-medium text-primary hover:underline"
                            >
                                <Layers class="size-3" />
                                {{ leech.deck_title }}
                            </Link>
                            <Badge variant="destructive" class="font-mono text-[10px]">
                                {{ leech.again_count }} again · {{ leech.lapse_rate.toFixed(0) }}% lapse
                            </Badge>
                            <span class="font-mono text-[11px] text-muted-foreground">
                                {{ leech.total_reviews }} reviews
                            </span>
                        </div>
                        <MarkdownContent :content="leech.front" size="sm" class="font-medium text-foreground" />
                    </div>

                    <div class="flex shrink-0 items-center gap-2">
                        <Button as-child size="xs" variant="outline">
                            <Link :href="`/decks/${leech.deck_id}/study?mode=hard`" prefetch>
                                <HelpCircle />
                                Study Hard
                            </Link>
                        </Button>
                    </div>
                </div>
            </div>
        </CardContent>
    </Card>
</template>
