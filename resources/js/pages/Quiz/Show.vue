<script setup lang="ts">
import { Head, Link } from '@inertiajs/vue3';
import { useStream } from '@laravel/stream-vue';
import {
    ArrowLeft,
    ArrowRight,
    CheckCircle2,
    History,
    Moon,
    RefreshCw,
    RotateCcw,
    Sparkles,
    Sun,
    X,
    XCircle,
} from '@/components/icons';
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import MarkdownContent from '@/components/MarkdownContent.vue';
import MatchingQuestion from '@/components/quiz/MatchingQuestion.vue';
import MultipleSelectQuestion from '@/components/quiz/MultipleSelectQuestion.vue';
import SingleChoiceQuestion from '@/components/quiz/SingleChoiceQuestion.vue';
import TrueFalseQuestion from '@/components/quiz/TrueFalseQuestion.vue';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Kbd } from '@/components/ui/kbd';
import { Progress } from '@/components/ui/progress';
import { ScrollArea } from '@/components/ui/scroll-area';
import { Separator } from '@/components/ui/separator';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet';
import { useTheme } from '@/composables/useTheme';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import type { QuizAnswer, SessionQuizQuestion, ShuffledRightItem } from '@/lib/quiz';
import {
    buildExplainPayload,
    buildQuizSummaryPayload,
    isAnswerCorrect,
    matchingScoreSummary,
    questionTypeLabel,
    resolveCorrectIndices,
} from '@/lib/quiz';
import type { AiProvider, Deck, QuizQuestion, QuizSessionLog } from '@/types/gabay';

const props = defineProps<{
    deck: Deck;
    questions: QuizQuestion[];
    session_logs: QuizSessionLog[];
    tutor_provider: AiProvider;
    tutor_model: string;
}>();

const tutorProviderLabel = computed(() => (props.tutor_provider === 'google_ai_studio' ? 'Google AI' : 'Ollama'));
const tutorHeading = computed(() =>
    props.tutor_provider === 'google_ai_studio' ? 'Google AI Studio Tutor' : 'Ollama Tutor',
);
const tutorThinkingLabel = computed(() =>
    props.tutor_provider === 'google_ai_studio' ? 'Thinking with Google AI…' : 'Thinking locally…',
);

const { theme, toggleTheme } = useTheme();
const { notifyApiError } = useToast();

function shuffleArray<T>(items: T[]): T[] {
    const copy = [...items];
    for (let i = copy.length - 1; i > 0; i -= 1) {
        let j: number;
        if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
            const buf = new Uint32Array(1);
            crypto.getRandomValues(buf);
            j = buf[0] % (i + 1);
        } else {
            j = Math.floor(Math.random() * (i + 1));
        }
        [copy[i], copy[j]] = [copy[j], copy[i]];
    }
    return copy;
}

function buildSessionQuestions(source: QuizQuestion[], shuffleOrder: boolean): SessionQuizQuestion[] {
    const ordered = shuffleOrder ? shuffleArray(source) : [...source];
    return ordered.map((question) => {
        if (question.question_type === 'matching') {
            const shuffledRightItems: ShuffledRightItem[] = shuffleArray(
                question.matching_pairs.map((pair, originalIndex) => ({
                    text: pair.right,
                    originalIndex,
                })),
            );
            if (shuffledRightItems.length >= 2 && shuffledRightItems.every((item, idx) => item.originalIndex === idx)) {
                [shuffledRightItems[0], shuffledRightItems[1]] = [shuffledRightItems[1], shuffledRightItems[0]];
            }

            return {
                ...question,
                shuffledOptions: [],
                shuffledRightItems,
            };
        }

        const baseOptions = question.options.map((text, originalIndex) => ({
            text,
            originalIndex,
        }));

        return {
            ...question,
            shuffledOptions: question.question_type === 'true_false' ? baseOptions : shuffleArray(baseOptions),
            shuffledRightItems: [],
        };
    });
}

function formatCompletedAt(iso: string): string {
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) {
        return iso;
    }
    return date.toLocaleString(undefined, {
        dateStyle: 'medium',
        timeStyle: 'short',
    });
}

function scoreBadgeVariant(percent: number): 'success' | 'warning' | 'destructive' {
    if (percent >= 80) return 'success';
    if (percent >= 50) return 'warning';
    return 'destructive';
}

const sessionQuestions = ref<SessionQuizQuestion[]>(buildSessionQuestions(props.questions, false));
const sessionLogs = ref<QuizSessionLog[]>([...props.session_logs]);
const sessionMode = ref<'full' | 'missed'>('full');
const currentIndex = ref(0);
const answers = ref<Record<number, QuizAnswer>>({});
const draftMultipleSelection = ref<number[]>([]);
const draftMatches = ref<Record<number, number>>({});
const activeMatchLeft = ref<number | null>(
    sessionQuestions.value[0]?.question_type === 'matching' && sessionQuestions.value[0].matching_pairs.length > 0
        ? 0
        : null,
);
const finished = ref(false);
const quizRunId = ref(0);
const savingSession = ref(false);
const sessionSaveError = ref<string | null>(null);
const explainingQuestionId = ref<number | null>(null);
const tutorPaneEl = ref<HTMLElement | null>(null);
const streamError = ref<string | null>(null);
const sessionExplanationCache = ref<Record<string, string>>({});
const activeCachedExplanation = ref<string | null>(null);
const explanationServedFromCache = ref(false);
const activeExplanationCacheKey = ref<string | null>(null);
const summaryVisible = ref(false);
const summaryError = ref<string | null>(null);
const cachedRunSummary = ref<string | null>(null);
const breakdownFilter = ref<'all' | 'missed'>('all');
let sessionSaveController: AbortController | null = null;

const explanationUrl = computed(() =>
    explainingQuestionId.value ? `/quiz-questions/${explainingQuestionId.value}/explanations` : '',
);

const {
    data: streamedExplanation,
    isFetching,
    isStreaming,
    send,
    cancel,
    clearData,
} = useStream(explanationUrl, {
    onResponse: (response) => {
        explanationServedFromCache.value = response.headers.get('x-gabay-cache') === 'hit';
    },
    onFinish: () => {
        if (activeExplanationCacheKey.value && streamedExplanation.value.trim().length > 0 && !streamError.value) {
            sessionExplanationCache.value[activeExplanationCacheKey.value] = streamedExplanation.value;
        }
    },
    onError: (err) => {
        const message = parseUnknownErrorMessage(err, 'Could not load AI explanation.');
        streamError.value = message;
        notifyApiError(message, {
            fallbackTitle: 'AI explanation failed',
            key: 'quiz-ai-explain',
        });
    },
});

const displayedExplanation = computed(() => activeCachedExplanation.value ?? streamedExplanation.value);

const summaryUrl = computed(() => `/decks/${props.deck.id}/quiz/summaries`);

const {
    data: streamedSummary,
    isFetching: isSummaryFetching,
    isStreaming: isSummaryStreaming,
    send: sendSummary,
    cancel: cancelSummary,
    clearData: clearSummaryData,
} = useStream(summaryUrl, {
    onFinish: () => {
        if (streamedSummary.value.trim().length > 0 && !summaryError.value) {
            cachedRunSummary.value = streamedSummary.value;
        }
    },
    onError: (err) => {
        if (!finished.value) return;
        const message = parseUnknownErrorMessage(err, 'Could not load AI performance summary.');
        summaryError.value = message;
        notifyApiError(message, {
            fallbackTitle: 'AI summary failed',
            key: 'quiz-ai-summary',
        });
    },
});

const displayedSummary = computed(() => cachedRunSummary.value ?? streamedSummary.value);

const currentQuestion = computed(() => sessionQuestions.value[currentIndex.value] ?? null);
const currentAnswer = computed(() => (currentQuestion.value ? answers.value[currentQuestion.value.id] : undefined));
const isAnswered = computed(() => currentAnswer.value !== undefined);
const isCurrentCorrect = computed(
    () => currentQuestion.value !== null && isAnswerCorrect(currentQuestion.value, currentAnswer.value),
);

const needsExplicitSubmit = computed(
    () =>
        currentQuestion.value?.question_type === 'multiple_select' ||
        currentQuestion.value?.question_type === 'matching',
);

const canSubmitDraft = computed(() => {
    const q = currentQuestion.value;
    if (!q || isAnswered.value) return false;
    if (q.question_type === 'multiple_select') {
        return draftMultipleSelection.value.length > 0;
    }
    if (q.question_type === 'matching') {
        return Object.keys(draftMatches.value).length === q.matching_pairs.length;
    }
    return false;
});

const currentMatchingSummary = computed(() =>
    currentQuestion.value ? matchingScoreSummary(currentQuestion.value, currentAnswer.value) : null,
);

const feedbackTitle = computed(() => {
    if (isCurrentCorrect.value) {
        return 'Correct!';
    }
    if (currentQuestion.value?.question_type === 'matching' && currentMatchingSummary.value) {
        return `${currentMatchingSummary.value.matchedCorrect} of ${currentMatchingSummary.value.total} pairs matched correctly.`;
    }
    return 'Not quite.';
});

const showTutorPane = computed(
    () =>
        currentQuestion.value !== null &&
        explainingQuestionId.value === currentQuestion.value.id &&
        (isFetching.value || isStreaming.value || Boolean(displayedExplanation.value) || Boolean(streamError.value)),
);

const answeredCount = computed(() => Object.keys(answers.value).length);

const correctCount = computed(
    () => sessionQuestions.value.filter((q) => isAnswerCorrect(q, answers.value[q.id])).length,
);

const wrongCount = computed(
    () =>
        sessionQuestions.value.filter(
            (q) => answers.value[q.id] !== undefined && !isAnswerCorrect(q, answers.value[q.id]),
        ).length,
);

const missedQuestions = computed(() =>
    sessionQuestions.value.filter((q) => answers.value[q.id] !== undefined && !isAnswerCorrect(q, answers.value[q.id])),
);

const remainingCount = computed(() => Math.max(0, sessionQuestions.value.length - answeredCount.value));

const progressPercent = computed(() => {
    if (sessionQuestions.value.length === 0) return 0;
    return Math.min(100, Math.round((answeredCount.value / sessionQuestions.value.length) * 100));
});

const scorePercent = computed(() => {
    if (sessionQuestions.value.length === 0) return 0;
    return Math.round((correctCount.value / sessionQuestions.value.length) * 100);
});

const filteredBreakdownQuestions = computed(() => {
    if (breakdownFilter.value === 'missed') {
        return sessionQuestions.value.filter((q) => !isAnswerCorrect(q, answers.value[q.id]));
    }
    return sessionQuestions.value;
});

const questionNumberById = computed(() => {
    const map = new Map<number, number>();
    sessionQuestions.value.forEach((q, idx) => {
        map.set(q.id, idx + 1);
    });
    return map;
});

interface BreakdownItem {
    question: SessionQuizQuestion;
    number: number;
    correct: boolean;
    correctIndices: number[];
    answer: QuizAnswer | undefined;
}

const breakdownItems = computed<BreakdownItem[]>(() =>
    filteredBreakdownQuestions.value.map((q) => ({
        question: q,
        number: questionNumberById.value.get(q.id) ?? 0,
        correct: isAnswerCorrect(q, answers.value[q.id]),
        correctIndices: resolveCorrectIndices(q),
        answer: answers.value[q.id],
    })),
);

function resetDraftForQuestion(q: SessionQuizQuestion | null): void {
    draftMultipleSelection.value = [];
    draftMatches.value = {};
    activeMatchLeft.value = q?.question_type === 'matching' && q.matching_pairs.length > 0 ? 0 : null;
}

function selectSingleOption(originalIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isAnswered.value) return;
    if (q.question_type !== 'single_choice' && q.question_type !== 'true_false') return;
    answers.value[q.id] = { kind: 'single', index: originalIndex };
}

function toggleMultipleOption(originalIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isAnswered.value || q.question_type !== 'multiple_select') return;
    if (draftMultipleSelection.value.includes(originalIndex)) {
        draftMultipleSelection.value = draftMultipleSelection.value.filter((idx) => idx !== originalIndex);
    } else {
        draftMultipleSelection.value = [...draftMultipleSelection.value, originalIndex];
    }
}

function selectMatchLeft(leftIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isAnswered.value || q.question_type !== 'matching') return;
    if (leftIndex < 0 || leftIndex >= q.matching_pairs.length) return;
    activeMatchLeft.value = leftIndex;
}

function selectMatchRight(rightOriginalIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isAnswered.value || q.question_type !== 'matching') return;

    const total = q.matching_pairs.length;
    let targetLeft = activeMatchLeft.value;
    if (targetLeft === null || targetLeft < 0 || targetLeft >= total) {
        targetLeft =
            Array.from({ length: total }, (_, idx) => idx).find((idx) => draftMatches.value[idx] === undefined) ?? 0;
    }

    const next: Record<number, number> = {};
    for (const [leftStr, rightVal] of Object.entries(draftMatches.value)) {
        if (rightVal !== rightOriginalIndex) {
            next[Number(leftStr)] = rightVal;
        }
    }
    next[targetLeft] = rightOriginalIndex;
    draftMatches.value = next;

    let nextActive: number | null = null;
    for (let offset = 1; offset <= total; offset += 1) {
        const candidate = (targetLeft + offset) % total;
        if (next[candidate] === undefined) {
            nextActive = candidate;
            break;
        }
    }
    activeMatchLeft.value = nextActive;
}

function unmatchLeft(leftIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isAnswered.value || q.question_type !== 'matching') return;
    const next = { ...draftMatches.value };
    delete next[leftIndex];
    draftMatches.value = next;
    activeMatchLeft.value = leftIndex;
}

function clearMatches(): void {
    const q = currentQuestion.value;
    if (!q || isAnswered.value || q.question_type !== 'matching') return;
    draftMatches.value = {};
    activeMatchLeft.value = q.matching_pairs.length > 0 ? 0 : null;
}

function submitCurrentDraft(): void {
    const q = currentQuestion.value;
    if (!q || isAnswered.value) return;

    if (q.question_type === 'multiple_select') {
        if (draftMultipleSelection.value.length === 0) return;
        const indices = [...new Set(draftMultipleSelection.value)].sort((a, b) => a - b);
        answers.value[q.id] = { kind: 'multiple', indices };
        return;
    }

    if (q.question_type === 'matching') {
        const total = q.matching_pairs.length;
        if (Object.keys(draftMatches.value).length !== total) return;
        const matches = Array.from({ length: total }, (_, idx) => draftMatches.value[idx]);
        answers.value[q.id] = { kind: 'matching', matches };
    }
}

async function saveSessionLog(): Promise<void> {
    if (savingSession.value || sessionQuestions.value.length === 0) return;

    const runId = quizRunId.value;
    sessionSaveController?.abort();
    const controller = new AbortController();
    sessionSaveController = controller;
    savingSession.value = true;
    sessionSaveError.value = null;

    try {
        const res = await fetch(`/decks/${props.deck.id}/quiz`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
            signal: controller.signal,
            body: JSON.stringify({
                total_questions: sessionQuestions.value.length,
                correct_count: correctCount.value,
                wrong_count: wrongCount.value,
            }),
        });

        if (!res.ok) {
            throw new Error(await extractResponseErrorMessage(res, 'Could not save quiz session'));
        }

        const created = (await res.json()) as QuizSessionLog;
        if (controller.signal.aborted || quizRunId.value !== runId) {
            return;
        }
        sessionLogs.value = [created, ...sessionLogs.value].slice(0, 20);
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') {
            return;
        }
        if (quizRunId.value === runId) {
            const message = parseUnknownErrorMessage(err, 'Failed to log quiz session.');
            sessionSaveError.value = message;
            notifyApiError(message, {
                fallbackTitle: 'Could not save quiz session',
                key: 'quiz-save-session',
            });
        }
    } finally {
        if (sessionSaveController === controller) {
            sessionSaveController = null;
            savingSession.value = false;
        }
    }
}

function nextQuestion(): void {
    if (finished.value) return;

    cancel();
    clearData();
    streamError.value = null;
    activeCachedExplanation.value = null;
    explanationServedFromCache.value = false;
    activeExplanationCacheKey.value = null;
    explainingQuestionId.value = null;

    if (currentIndex.value + 1 < sessionQuestions.value.length) {
        currentIndex.value += 1;
        resetDraftForQuestion(sessionQuestions.value[currentIndex.value] ?? null);
    } else {
        finished.value = true;
        breakdownFilter.value = 'all';
        void saveSessionLog();
    }
}

function startQuizRun(sourceQuestions: QuizQuestion[], mode: 'full' | 'missed'): void {
    sessionSaveController?.abort();
    sessionSaveController = null;
    savingSession.value = false;
    quizRunId.value += 1;
    sessionMode.value = mode;
    sessionQuestions.value = buildSessionQuestions(sourceQuestions, true);
    answers.value = {};
    currentIndex.value = 0;
    resetDraftForQuestion(sessionQuestions.value[0] ?? null);
    finished.value = false;
    breakdownFilter.value = 'all';
    sessionSaveError.value = null;
    streamError.value = null;
    activeCachedExplanation.value = null;
    explanationServedFromCache.value = false;
    activeExplanationCacheKey.value = null;
    explainingQuestionId.value = null;
    summaryVisible.value = false;
    summaryError.value = null;
    cachedRunSummary.value = null;
    cancel();
    clearData();
    cancelSummary();
    clearSummaryData();
}

function retakeFullQuiz(): void {
    startQuizRun(props.questions, 'full');
}

function retakeMissedQuestions(): void {
    const missedIds = new Set(missedQuestions.value.map((q) => q.id));
    if (missedIds.size === 0) return;

    const subset = props.questions.filter((q) => missedIds.has(q.id));
    if (subset.length === 0) return;

    startQuizRun(subset, 'missed');
}

function requestPerformanceSummary(forceRefresh = false): void {
    const payload = buildQuizSummaryPayload(sessionQuestions.value, answers.value);
    if (payload.results.length === 0) return;

    summaryVisible.value = true;
    summaryError.value = null;

    if (!forceRefresh && cachedRunSummary.value) {
        return;
    }

    cachedRunSummary.value = null;
    cancelSummary();
    clearSummaryData();
    sendSummary(payload);
}

function hidePerformanceSummary(): void {
    if (isSummaryFetching.value || isSummaryStreaming.value) {
        cancelSummary();
    }
    summaryVisible.value = false;
}

function buildExplainCacheKey(question: SessionQuizQuestion, answer: QuizAnswer | undefined): string {
    if (question.question_type === 'matching') {
        const matches = answer?.kind === 'matching' ? answer.matches : [];
        return `${question.id}:matching:${matches.join(',')}`;
    }

    if (question.question_type === 'multiple_select') {
        const indices = answer?.kind === 'multiple' ? [...answer.indices].sort((a, b) => a - b) : [];
        return `${question.id}:multiple:${indices.join(',')}`;
    }

    const index = answer?.kind === 'single' ? answer.index : 0;
    return `${question.id}:single:${index}`;
}

async function explainWithAi(question: SessionQuizQuestion): Promise<void> {
    const answer = answers.value[question.id];
    const cacheKey = buildExplainCacheKey(question, answer);
    const cached = sessionExplanationCache.value[cacheKey];

    streamError.value = null;
    activeExplanationCacheKey.value = cacheKey;

    if (cached) {
        cancel();
        clearData();
        activeCachedExplanation.value = cached;
        explanationServedFromCache.value = true;
        explainingQuestionId.value = question.id;

        if (!finished.value && typeof window !== 'undefined' && window.innerWidth < 1024) {
            await nextTick();
            tutorPaneEl.value?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
        }
        return;
    }

    activeCachedExplanation.value = null;
    explanationServedFromCache.value = false;

    const payload = buildExplainPayload(question, answer);
    const urlChanged = explainingQuestionId.value !== question.id;

    if (urlChanged) {
        cancel();
        clearData();
        explainingQuestionId.value = question.id;
        // Let useStream flush its URL watcher before starting the request, otherwise it aborts the fetch.
        await nextTick();
        if (explainingQuestionId.value !== question.id) {
            return;
        }
    } else {
        clearData();
    }

    send(payload);

    if (!finished.value && typeof window !== 'undefined' && window.innerWidth < 1024) {
        await nextTick();
        tutorPaneEl.value?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    }
}

function closeTutorPane(): void {
    cancel();
    explainingQuestionId.value = null;
    streamError.value = null;
    activeCachedExplanation.value = null;
    explanationServedFromCache.value = false;
    activeExplanationCacheKey.value = null;
    clearData();
}

function formatYourAnswerSummary(question: SessionQuizQuestion): string {
    const answer = answers.value[question.id];
    if (!answer) return 'Unanswered';

    if (answer.kind === 'single') {
        return question.options[answer.index] ?? 'Unknown option';
    }

    if (answer.kind === 'multiple') {
        if (answer.indices.length === 0) return 'None selected';
        return answer.indices.map((idx) => question.options[idx] ?? `Option ${idx + 1}`).join(', ');
    }

    const summary = matchingScoreSummary(question, answer);
    return summary ? `${summary.matchedCorrect} of ${summary.total} pairs matched correctly` : 'Submitted';
}

function formatCorrectAnswerSummary(question: SessionQuizQuestion): string {
    if (question.question_type === 'matching') {
        return question.matching_pairs.map((pair) => `${pair.left} -> ${pair.right}`).join(' · ');
    }

    return resolveCorrectIndices(question)
        .map((idx) => question.options[idx] ?? `Option ${idx + 1}`)
        .join(', ');
}

function handleKeydown(event: KeyboardEvent): void {
    if (finished.value || !currentQuestion.value) return;
    const tag = (event.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;

    const q = currentQuestion.value;

    if (!isAnswered.value) {
        const key = event.key.toLowerCase();

        if (q.question_type === 'true_false') {
            if (key === 't' || key === '1' || key === 'a') {
                event.preventDefault();
                selectSingleOption(0);
            } else if (key === 'f' || key === '2' || key === 'b') {
                event.preventDefault();
                selectSingleOption(1);
            }
            return;
        }

        if (q.question_type === 'matching') {
            if (key >= '1' && key <= '8') {
                const leftIdx = Number(key) - 1;
                if (leftIdx < q.matching_pairs.length) {
                    event.preventDefault();
                    selectMatchLeft(leftIdx);
                }
            } else if (key >= 'a' && key <= 'h') {
                const rightDisplayIdx = key.charCodeAt(0) - 97;
                const targetRight = q.shuffledRightItems[rightDisplayIdx];
                if (targetRight) {
                    event.preventDefault();
                    selectMatchRight(targetRight.originalIndex);
                }
            } else if (event.key === 'Backspace' && activeMatchLeft.value !== null) {
                if (draftMatches.value[activeMatchLeft.value] !== undefined) {
                    event.preventDefault();
                    unmatchLeft(activeMatchLeft.value);
                }
            } else if (event.key === 'Enter' && canSubmitDraft.value) {
                event.preventDefault();
                submitCurrentDraft();
            }
            return;
        }

        const indexMap: Record<string, number> = {
            '1': 0,
            '2': 1,
            '3': 2,
            '4': 3,
            '5': 4,
            '6': 5,
            a: 0,
            b: 1,
            c: 2,
            d: 3,
            e: 4,
            f: 5,
        };
        const displayIdx = indexMap[key];
        if (displayIdx !== undefined) {
            const targetOption = q.shuffledOptions[displayIdx];
            if (targetOption) {
                event.preventDefault();
                if (q.question_type === 'multiple_select') {
                    toggleMultipleOption(targetOption.originalIndex);
                } else {
                    selectSingleOption(targetOption.originalIndex);
                }
            }
        } else if (event.key === 'Enter' && q.question_type === 'multiple_select' && canSubmitDraft.value) {
            event.preventDefault();
            submitCurrentDraft();
        }
        return;
    }

    if (event.key === 'Enter' || event.key === 'ArrowRight') {
        event.preventDefault();
        nextQuestion();
    } else if (keyMatchesExplain(event) && !isFetching.value && !isStreaming.value) {
        event.preventDefault();
        void explainWithAi(q);
    }
}

function keyMatchesExplain(event: KeyboardEvent): boolean {
    return event.key.toLowerCase() === 'e';
}

onMounted(() => window.addEventListener('keydown', handleKeydown));
onBeforeUnmount(() => {
    window.removeEventListener('keydown', handleKeydown);
    cancel();
    cancelSummary();
    sessionSaveController?.abort();
    sessionSaveController = null;
});
</script>

<template>
    <Head :title="`Quiz — ${deck.title}`" />
    <div class="flex min-h-0 flex-1 flex-col">
        <!-- Slim Single-Row Focus Topbar -->
        <header class="sticky top-0 z-30 border-b border-border bg-card/95 backdrop-blur">
            <div
                class="mx-auto flex h-12 w-full max-w-[1440px] items-center justify-between gap-2 px-3 sm:gap-3 sm:px-6"
            >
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
                        <Badge
                            v-if="sessionMode === 'missed' && sessionQuestions.length > 0"
                            variant="warning"
                            class="hidden shrink-0 text-[11px] sm:inline-flex"
                        >
                            Missed Retake
                        </Badge>
                        <Badge
                            v-if="sessionQuestions.length > 0 && !finished"
                            variant="outline"
                            class="hidden shrink-0 font-mono text-[11px] sm:inline-flex"
                        >
                            {{ currentIndex + 1 }} / {{ sessionQuestions.length }}
                        </Badge>
                    </div>
                </div>

                <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
                    <template v-if="sessionQuestions.length > 0">
                        <Badge variant="success" class="font-mono">
                            <CheckCircle2 />
                            {{ correctCount }}
                        </Badge>
                        <Badge variant="destructive" class="font-mono">
                            <XCircle />
                            {{ wrongCount }}
                        </Badge>
                        <Badge v-if="!finished" variant="secondary" class="hidden font-mono sm:inline-flex">
                            {{ remainingCount }} left
                        </Badge>
                    </template>

                    <Sheet v-if="sessionLogs.length > 0">
                        <SheetTrigger as-child>
                            <Button variant="outline" size="sm" class="h-7 gap-1 px-2 text-xs sm:gap-1.5 sm:px-2.5">
                                <History />
                                <span class="hidden md:inline">History</span>
                                <span class="font-mono text-muted-foreground">{{ sessionLogs.length }}</span>
                            </Button>
                        </SheetTrigger>
                        <SheetContent class="flex w-[88vw] max-w-sm flex-col">
                            <SheetHeader>
                                <SheetTitle>Previous Quiz Sessions</SheetTitle>
                                <SheetDescription>
                                    Latest {{ sessionLogs.length }} logged attempts for {{ deck.title }}.
                                </SheetDescription>
                            </SheetHeader>
                            <ScrollArea type="auto" class="min-h-0 flex-auto">
                                <div class="px-4 pb-6">
                                    <div class="flex flex-col divide-y divide-border rounded-lg border border-border">
                                        <div
                                            v-for="log in sessionLogs"
                                            :key="log.id"
                                            class="flex items-center justify-between gap-3 px-3.5 py-3 text-xs"
                                        >
                                            <div class="flex flex-col gap-0.5">
                                                <span class="font-medium text-foreground">
                                                    {{ formatCompletedAt(log.completed_at) }}
                                                </span>
                                                <span class="text-muted-foreground">
                                                    {{ log.correct_count }} correct · {{ log.wrong_count }} wrong ·
                                                    {{ log.total_questions }} total
                                                </span>
                                            </div>
                                            <Badge :variant="scoreBadgeVariant(log.score_percent)" class="font-mono">
                                                {{ log.score_percent }}%
                                            </Badge>
                                        </div>
                                    </div>
                                </div>
                            </ScrollArea>
                        </SheetContent>
                    </Sheet>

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

            <!-- Edge-to-edge thin progress indicator (zero extra vertical space) -->
            <Progress
                v-if="sessionQuestions.length > 0 && !finished"
                :model-value="progressPercent"
                class="h-1 rounded-none bg-secondary"
            />
        </header>

        <!-- Maximized Workspace Container -->
        <div class="mx-auto flex w-full max-w-[1440px] flex-1 flex-col px-3 py-3 sm:px-6 sm:py-4 lg:py-5">
            <Transition name="stage-fade" mode="out-in">
                <!-- Empty state -->
                <div v-if="sessionQuestions.length === 0" key="empty" class="flex flex-1 items-center justify-center">
                    <Card class="w-full max-w-md text-center">
                        <CardHeader>
                            <CardTitle>No quiz questions yet</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <p class="text-sm text-muted-foreground">
                                No quiz questions have been generated or imported for this deck yet.
                            </p>
                        </CardContent>
                        <CardFooter class="justify-center">
                            <Button as-child variant="outline">
                                <Link :href="`/decks/${deck.id}`" prefetch>
                                    <ArrowLeft />
                                    Return to Deck
                                </Link>
                            </Button>
                        </CardFooter>
                    </Card>
                </div>

                <!-- Active Question Stage: Wide, Space-Maximized, Split-Pane Ready -->
                <div
                    v-else-if="!finished && currentQuestion"
                    key="active"
                    class="grid flex-1 grid-cols-1 items-stretch gap-4"
                    :class="
                        showTutorPane ? 'lg:grid-cols-[minmax(0,1fr)_400px] xl:grid-cols-[minmax(0,1fr)_440px]' : ''
                    "
                >
                    <Card class="flex flex-col justify-between gap-0 overflow-hidden py-0 shadow-xs">
                        <!-- Question Stem + Adaptive Interactive Body -->
                        <CardContent class="flex flex-1 flex-col justify-center gap-4 p-4 sm:gap-5 sm:p-7 lg:p-8">
                            <Transition name="question-slide" mode="out-in">
                                <div :key="`${currentQuestion.id}-${quizRunId}`" class="flex flex-col gap-5">
                                    <div class="flex flex-col gap-2">
                                        <div
                                            class="flex flex-wrap items-center justify-between gap-2 text-xs font-medium text-muted-foreground"
                                        >
                                            <div class="flex items-center gap-2">
                                                <span class="uppercase tracking-wider">
                                                    Question {{ currentIndex + 1 }} of {{ sessionQuestions.length }}
                                                </span>
                                                <Badge variant="secondary" class="text-[11px]">
                                                    {{ questionTypeLabel(currentQuestion.question_type) }}
                                                </Badge>
                                            </div>
                                            <span class="font-mono">{{ progressPercent }}% completed</span>
                                        </div>
                                        <h2
                                            class="text-lg leading-snug font-semibold tracking-tight break-words text-foreground sm:text-xl lg:text-2xl"
                                        >
                                            {{ currentQuestion.question }}
                                        </h2>
                                    </div>

                                    <MultipleSelectQuestion
                                        v-if="currentQuestion.question_type === 'multiple_select'"
                                        :question="currentQuestion"
                                        :draft-selection="draftMultipleSelection"
                                        :submitted-indices="
                                            currentAnswer?.kind === 'multiple' ? currentAnswer.indices : undefined
                                        "
                                        :is-answered="isAnswered"
                                        @toggle="toggleMultipleOption"
                                    />

                                    <TrueFalseQuestion
                                        v-else-if="currentQuestion.question_type === 'true_false'"
                                        :question="currentQuestion"
                                        :selected-index="
                                            currentAnswer?.kind === 'single' ? currentAnswer.index : undefined
                                        "
                                        :is-answered="isAnswered"
                                        @select="selectSingleOption"
                                    />

                                    <MatchingQuestion
                                        v-else-if="currentQuestion.question_type === 'matching'"
                                        :question="currentQuestion"
                                        :draft-matches="draftMatches"
                                        :active-left-index="activeMatchLeft"
                                        :submitted-matches="
                                            currentAnswer?.kind === 'matching' ? currentAnswer.matches : undefined
                                        "
                                        :is-answered="isAnswered"
                                        @select-left="selectMatchLeft"
                                        @select-right="selectMatchRight"
                                        @unmatch-left="unmatchLeft"
                                        @clear-all="clearMatches"
                                    />

                                    <SingleChoiceQuestion
                                        v-else
                                        :question="currentQuestion"
                                        :selected-index="
                                            currentAnswer?.kind === 'single' ? currentAnswer.index : undefined
                                        "
                                        :is-answered="isAnswered"
                                        @select="selectSingleOption"
                                    />

                                    <!-- Compact Inline Rationale Feedback -->
                                    <Transition name="reveal-fade">
                                        <Alert
                                            v-if="isAnswered"
                                            :variant="isCurrentCorrect ? 'success' : 'destructive'"
                                            class="py-3"
                                        >
                                            <CheckCircle2 v-if="isCurrentCorrect" animate-on-mount />
                                            <XCircle v-else animate-on-mount />
                                            <AlertTitle class="line-clamp-none leading-snug font-semibold">
                                                {{ feedbackTitle }}
                                            </AlertTitle>
                                            <AlertDescription
                                                v-if="currentQuestion.rationale"
                                                class="text-sm leading-relaxed break-words"
                                            >
                                                {{ currentQuestion.rationale }}
                                            </AlertDescription>
                                            <div
                                                class="col-span-full mt-2.5 flex flex-wrap items-center gap-2 sm:col-start-2 sm:mt-2"
                                            >
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    class="h-9 w-full justify-center bg-card/90 text-xs text-foreground shadow-2xs hover:bg-card sm:h-7 sm:w-auto sm:px-2.5"
                                                    :disabled="isFetching || isStreaming"
                                                    @click="explainWithAi(currentQuestion)"
                                                >
                                                    <Sparkles
                                                        :animate="isFetching || isStreaming"
                                                        class="size-3.5 text-brand-spark"
                                                    />
                                                    {{
                                                        isStreaming
                                                            ? 'Streaming…'
                                                            : `Explain with ${tutorProviderLabel}`
                                                    }}
                                                </Button>
                                            </div>
                                        </Alert>
                                    </Transition>
                                </div>
                            </Transition>
                        </CardContent>

                        <!-- Compact Sticky-feel Action Footer -->
                        <CardFooter
                            class="flex flex-col gap-3 border-t border-border bg-muted/35 px-4 py-3 sm:flex-row sm:flex-wrap sm:items-center sm:justify-between sm:px-7 sm:py-3.5"
                        >
                            <div class="hidden items-center gap-3 text-xs text-muted-foreground sm:flex">
                                <template v-if="!isAnswered">
                                    <span
                                        v-if="currentQuestion.question_type === 'true_false'"
                                        class="inline-flex items-center gap-1.5"
                                    >
                                        <Kbd>T</Kbd> / <Kbd>F</Kbd> or <Kbd>1</Kbd>–<Kbd>2</Kbd> to answer
                                    </span>
                                    <span
                                        v-else-if="currentQuestion.question_type === 'multiple_select'"
                                        class="inline-flex items-center gap-1.5"
                                    >
                                        <Kbd>A</Kbd>–<Kbd>{{
                                            String.fromCharCode(64 + currentQuestion.shuffledOptions.length)
                                        }}</Kbd>
                                        toggle · <Kbd>Enter</Kbd> check
                                    </span>
                                    <span
                                        v-else-if="currentQuestion.question_type === 'matching'"
                                        class="inline-flex items-center gap-1.5"
                                    >
                                        <Kbd>1</Kbd>–<Kbd>{{ currentQuestion.matching_pairs.length }}</Kbd> +
                                        <Kbd>A</Kbd>–<Kbd>{{
                                            String.fromCharCode(64 + currentQuestion.matching_pairs.length)
                                        }}</Kbd>
                                        pair · <Kbd>Enter</Kbd> check
                                    </span>
                                    <span v-else class="inline-flex items-center gap-1.5">
                                        <Kbd>A</Kbd>–<Kbd>{{
                                            String.fromCharCode(64 + currentQuestion.shuffledOptions.length)
                                        }}</Kbd>
                                        or <Kbd>1</Kbd>–<Kbd>{{ currentQuestion.shuffledOptions.length }}</Kbd> to
                                        answer
                                    </span>
                                </template>
                                <template v-else>
                                    <span class="inline-flex items-center gap-1.5"> <Kbd>Enter</Kbd> next </span>
                                    <span class="inline-flex items-center gap-1.5"> <Kbd>E</Kbd> explain </span>
                                </template>
                            </div>

                            <div class="flex w-full items-center justify-center sm:ml-auto sm:w-auto sm:justify-end">
                                <Button
                                    v-if="!isAnswered && needsExplicitSubmit"
                                    type="button"
                                    size="sm"
                                    class="h-10 w-full justify-center sm:h-8 sm:w-auto"
                                    :disabled="!canSubmitDraft"
                                    @click="submitCurrentDraft"
                                >
                                    Check Answer
                                </Button>
                                <span
                                    v-else-if="!isAnswered"
                                    class="w-full py-1 text-center text-xs font-medium text-muted-foreground sm:hidden"
                                >
                                    Tap an option to answer
                                </span>

                                <Button
                                    v-if="isAnswered"
                                    type="button"
                                    size="sm"
                                    class="h-10 w-full justify-center sm:h-8 sm:w-auto"
                                    @click="nextQuestion"
                                >
                                    {{
                                        currentIndex + 1 < sessionQuestions.length
                                            ? 'Next Question'
                                            : 'View Score Breakdown'
                                    }}
                                    <ArrowRight />
                                </Button>
                            </div>
                        </CardFooter>
                    </Card>

                    <!-- Docked Side Split-Pane for AI Tutor (keeps question & options visible!) -->
                    <Transition name="pane-slide">
                        <div v-if="showTutorPane" ref="tutorPaneEl" class="min-w-0 lg:sticky lg:top-16">
                            <Card
                                class="flex max-h-[70dvh] flex-col gap-0 overflow-hidden py-0 shadow-xs lg:max-h-[calc(100dvh-6rem)]"
                            >
                                <CardHeader
                                    class="flex shrink-0 flex-row items-center justify-between gap-2 border-b border-border bg-accent-tint/35 px-4 py-3"
                                >
                                    <div class="flex min-w-0 items-center gap-2">
                                        <Sparkles
                                            :animate="isFetching || isStreaming"
                                            class="size-4 shrink-0 text-brand-spark"
                                        />
                                        <div class="min-w-0">
                                            <div class="flex items-center gap-1.5">
                                                <CardTitle class="truncate text-sm">{{ tutorHeading }}</CardTitle>
                                                <Badge
                                                    v-if="explanationServedFromCache && displayedExplanation"
                                                    variant="secondary"
                                                    class="h-4 px-1.5 text-[10px] font-medium"
                                                >
                                                    Cached
                                                </Badge>
                                            </div>
                                            <p class="truncate font-mono text-[11px] text-muted-foreground">
                                                {{ props.tutor_model }}
                                            </p>
                                        </div>
                                    </div>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon-xs"
                                        aria-label="Close explanation"
                                        @click="closeTutorPane"
                                    >
                                        <X />
                                    </Button>
                                </CardHeader>

                                <ScrollArea type="auto" class="min-h-0 flex-auto">
                                    <CardContent class="p-4 pr-5">
                                        <p
                                            v-if="isFetching && !displayedExplanation"
                                            class="text-xs text-muted-foreground"
                                        >
                                            {{ tutorThinkingLabel }}
                                        </p>
                                        <Alert
                                            v-else-if="streamError && !displayedExplanation"
                                            variant="destructive"
                                            class="py-2.5"
                                        >
                                            <AlertDescription class="text-xs">{{ streamError }}</AlertDescription>
                                        </Alert>
                                        <MarkdownContent v-else :content="displayedExplanation" />
                                    </CardContent>
                                </ScrollArea>
                            </Card>
                        </div>
                    </Transition>
                </div>

                <!-- Results Summary Stage: Wide 2-Column Layout -->
                <div
                    v-else
                    key="results"
                    class="grid flex-1 grid-cols-1 items-start gap-5 lg:grid-cols-[340px_minmax(0,1fr)]"
                >
                    <!-- Left Sticky Score Column -->
                    <div class="flex flex-col gap-4 lg:sticky lg:top-16">
                        <Card class="gap-4 py-5 shadow-xs">
                            <CardHeader class="px-5 text-center">
                                <p class="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
                                    {{ sessionMode === 'missed' ? 'Missed Questions Retake' : 'Quiz Results' }}
                                </p>
                                <p class="mt-1 font-mono text-5xl font-bold tracking-tight text-foreground">
                                    {{ scorePercent }}%
                                </p>
                                <p class="text-xs text-muted-foreground">
                                    {{ correctCount }} of {{ sessionQuestions.length }} answered correctly
                                </p>
                                <p
                                    v-if="sessionMode === 'missed' && wrongCount === 0"
                                    class="mt-1 text-xs font-medium text-success"
                                >
                                    All missed questions mastered!
                                </p>
                            </CardHeader>

                            <CardContent class="flex flex-col gap-4 px-5">
                                <div class="grid grid-cols-3 gap-2">
                                    <div
                                        class="rounded-lg border border-success-border bg-success-subtle p-2.5 text-center"
                                    >
                                        <p class="text-[11px] font-medium text-success">Correct</p>
                                        <p class="mt-0.5 font-mono text-lg font-bold text-foreground">
                                            {{ correctCount }}
                                        </p>
                                    </div>
                                    <div
                                        class="rounded-lg border border-danger-border bg-danger-subtle p-2.5 text-center"
                                    >
                                        <p class="text-[11px] font-medium text-destructive">Wrong</p>
                                        <p class="mt-0.5 font-mono text-lg font-bold text-foreground">
                                            {{ wrongCount }}
                                        </p>
                                    </div>
                                    <div class="rounded-lg border border-border bg-secondary p-2.5 text-center">
                                        <p class="text-[11px] font-medium text-muted-foreground">Total</p>
                                        <p class="mt-0.5 font-mono text-lg font-bold text-foreground">
                                            {{ sessionQuestions.length }}
                                        </p>
                                    </div>
                                </div>

                                <p v-if="savingSession" class="text-center text-xs text-muted-foreground">
                                    Saving session log…
                                </p>
                                <Alert v-else-if="sessionSaveError" variant="destructive" class="py-2 text-xs">
                                    <AlertDescription>{{ sessionSaveError }}</AlertDescription>
                                </Alert>

                                <div class="flex flex-col gap-2">
                                    <Button
                                        v-if="wrongCount > 0"
                                        type="button"
                                        class="w-full"
                                        @click="retakeMissedQuestions"
                                    >
                                        <RefreshCw />
                                        Retake Missed ({{ wrongCount }})
                                    </Button>
                                    <Button
                                        type="button"
                                        :variant="wrongCount > 0 ? 'secondary' : 'default'"
                                        class="w-full"
                                        @click="retakeFullQuiz"
                                    >
                                        <RotateCcw />
                                        Retake Whole Quiz ({{ props.questions.length }})
                                    </Button>
                                    <Button as-child variant="outline" class="w-full">
                                        <Link :href="`/decks/${deck.id}`" prefetch>
                                            <ArrowLeft />
                                            Back to Deck
                                        </Link>
                                    </Button>
                                </div>
                            </CardContent>
                        </Card>
                    </div>

                    <!-- Right Wide Performance Summary & Question Breakdown -->
                    <div class="flex min-w-0 flex-col gap-4">
                        <Card v-if="!summaryVisible" class="border-accent-border/70 bg-accent-tint/25 py-3.5 shadow-xs">
                            <CardContent
                                class="flex flex-col gap-3 px-4 sm:flex-row sm:items-center sm:justify-between"
                            >
                                <div class="flex min-w-0 items-start gap-2.5">
                                    <Sparkles class="mt-0.5 size-4 shrink-0 text-brand-spark" />
                                    <div class="min-w-0">
                                        <p class="text-sm font-semibold text-foreground">Performance Summary</p>
                                        <p class="text-xs text-muted-foreground">
                                            Summarize what you did well, where you struggled, and what to focus on next.
                                        </p>
                                    </div>
                                </div>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    class="shrink-0 bg-card/90 text-xs shadow-2xs hover:bg-card"
                                    @click="requestPerformanceSummary(false)"
                                >
                                    <Sparkles class="size-3.5 text-brand-spark" />
                                    {{ cachedRunSummary ? 'Show Summary' : `Summarize with ${tutorProviderLabel}` }}
                                </Button>
                            </CardContent>
                        </Card>

                        <Card v-else class="gap-0 overflow-hidden py-0 shadow-xs">
                            <CardHeader
                                class="flex flex-row items-center justify-between gap-2 border-b border-border bg-accent-tint/35 px-4 py-3"
                            >
                                <div class="flex min-w-0 items-center gap-2">
                                    <Sparkles
                                        :animate="isSummaryFetching || isSummaryStreaming"
                                        class="size-4 shrink-0 text-brand-spark"
                                    />
                                    <div class="min-w-0">
                                        <CardTitle class="truncate text-sm">Performance Summary</CardTitle>
                                        <p class="truncate font-mono text-[11px] text-muted-foreground">
                                            {{ tutorHeading }} · {{ props.tutor_model }}
                                        </p>
                                    </div>
                                </div>
                                <div class="flex shrink-0 items-center gap-1.5">
                                    <Button
                                        v-if="
                                            !isSummaryFetching &&
                                            !isSummaryStreaming &&
                                            (displayedSummary || summaryError)
                                        "
                                        type="button"
                                        variant="outline"
                                        size="xs"
                                        class="h-7 gap-1 px-2 text-[11px]"
                                        @click="requestPerformanceSummary(true)"
                                    >
                                        <RefreshCw class="size-3" />
                                        Regenerate
                                    </Button>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon-xs"
                                        aria-label="Hide performance summary"
                                        @click="hidePerformanceSummary"
                                    >
                                        <X />
                                    </Button>
                                </div>
                            </CardHeader>
                            <CardContent class="p-4">
                                <p v-if="isSummaryFetching && !displayedSummary" class="text-xs text-muted-foreground">
                                    {{ tutorThinkingLabel }} Analyzing your {{ sessionQuestions.length }} answers…
                                </p>
                                <Alert
                                    v-else-if="summaryError && !displayedSummary"
                                    variant="destructive"
                                    class="py-2.5"
                                >
                                    <AlertDescription class="text-xs">{{ summaryError }}</AlertDescription>
                                </Alert>
                                <MarkdownContent v-else :content="displayedSummary" />
                            </CardContent>
                        </Card>

                        <div class="flex min-w-0 flex-col gap-3">
                            <div class="flex flex-wrap items-center justify-between gap-2">
                                <h2 class="text-sm font-semibold text-foreground">
                                    Question Breakdown ({{ filteredBreakdownQuestions.length }})
                                </h2>
                                <div class="flex items-center gap-1.5">
                                    <Button
                                        type="button"
                                        size="xs"
                                        :variant="breakdownFilter === 'all' ? 'default' : 'outline'"
                                        @click="breakdownFilter = 'all'"
                                    >
                                        All ({{ sessionQuestions.length }})
                                    </Button>
                                    <Button
                                        type="button"
                                        size="xs"
                                        :variant="breakdownFilter === 'missed' ? 'default' : 'outline'"
                                        @click="breakdownFilter = 'missed'"
                                    >
                                        Missed ({{ wrongCount }})
                                    </Button>
                                </div>
                            </div>

                            <Card v-if="filteredBreakdownQuestions.length === 0" class="py-8 text-center">
                                <CardContent>
                                    <p class="text-sm font-medium text-foreground">
                                        Perfect score — no missed questions!
                                    </p>
                                </CardContent>
                            </Card>

                            <div v-else class="grid grid-cols-1 gap-3 xl:grid-cols-2">
                                <Card
                                    v-for="item in breakdownItems"
                                    :key="item.question.id"
                                    class="gap-3 py-4 shadow-xs"
                                >
                                    <CardContent class="flex flex-col gap-2.5 px-4">
                                        <div class="flex items-start justify-between gap-3">
                                            <div class="flex min-w-0 flex-col gap-1">
                                                <Badge variant="secondary" class="w-fit text-[10px]">
                                                    {{ questionTypeLabel(item.question.question_type) }}
                                                </Badge>
                                                <p
                                                    class="text-sm leading-snug font-semibold break-words text-foreground"
                                                >
                                                    {{ item.number }}.
                                                    {{ item.question.question }}
                                                </p>
                                            </div>
                                            <Badge :variant="item.correct ? 'success' : 'destructive'" class="shrink-0">
                                                {{ item.correct ? 'Correct' : 'Missed' }}
                                            </Badge>
                                        </div>

                                        <div class="flex flex-col gap-1.5 text-xs">
                                            <template v-if="item.question.question_type === 'multiple_select'">
                                                <div
                                                    v-if="item.answer !== undefined && !item.correct"
                                                    class="flex flex-col gap-0.5 text-destructive"
                                                >
                                                    <p class="font-medium">Your answers:</p>
                                                    <ul class="list-disc pl-4 font-medium">
                                                        <li
                                                            v-for="idx in item.answer?.kind === 'multiple'
                                                                ? item.answer.indices
                                                                : []"
                                                            :key="idx"
                                                            class="break-words"
                                                        >
                                                            {{ item.question.options[idx] ?? `Option ${idx + 1}` }}
                                                        </li>
                                                    </ul>
                                                </div>
                                                <div class="flex flex-col gap-0.5 text-foreground">
                                                    <p class="font-medium">Correct answers:</p>
                                                    <ul class="list-disc pl-4 font-semibold text-success">
                                                        <li
                                                            v-for="idx in item.correctIndices"
                                                            :key="idx"
                                                            class="break-words"
                                                        >
                                                            {{ item.question.options[idx] ?? `Option ${idx + 1}` }}
                                                        </li>
                                                    </ul>
                                                </div>
                                            </template>

                                            <template v-else-if="item.question.question_type === 'matching'">
                                                <p
                                                    v-if="item.answer !== undefined && !item.correct"
                                                    class="break-words text-destructive"
                                                >
                                                    Your answer:
                                                    <span class="font-medium">{{
                                                        formatYourAnswerSummary(item.question)
                                                    }}</span>
                                                </p>
                                                <div class="flex flex-col gap-0.5 text-foreground">
                                                    <p class="font-medium">Correct matches:</p>
                                                    <ul class="flex flex-col gap-0.5 pl-1 font-semibold text-success">
                                                        <li
                                                            v-for="(pair, pairIdx) in item.question.matching_pairs"
                                                            :key="pairIdx"
                                                            class="break-words"
                                                        >
                                                            {{ pair.left }} → {{ pair.right }}
                                                        </li>
                                                    </ul>
                                                </div>
                                            </template>

                                            <template v-else>
                                                <p
                                                    v-if="item.answer !== undefined && !item.correct"
                                                    class="break-words text-destructive"
                                                >
                                                    Your answer:
                                                    <span class="font-medium">{{
                                                        formatYourAnswerSummary(item.question)
                                                    }}</span>
                                                </p>
                                                <p class="break-words text-foreground">
                                                    Correct answer:
                                                    <span class="font-semibold text-success">
                                                        {{ formatCorrectAnswerSummary(item.question) }}
                                                    </span>
                                                </p>
                                            </template>

                                            <p
                                                v-if="item.question.rationale"
                                                class="pt-0.5 leading-relaxed break-words text-muted-foreground"
                                            >
                                                {{ item.question.rationale }}
                                            </p>
                                        </div>

                                        <div v-if="!item.correct" class="pt-1">
                                            <Button
                                                type="button"
                                                variant="outline"
                                                size="xs"
                                                class="h-8 w-full justify-center sm:h-6 sm:w-auto"
                                                :disabled="isFetching || isStreaming"
                                                @click="explainWithAi(item.question)"
                                            >
                                                <Sparkles
                                                    :animate="
                                                        explainingQuestionId === item.question.id &&
                                                        (isFetching || isStreaming)
                                                    "
                                                />
                                                Explain with {{ tutorProviderLabel }}
                                            </Button>
                                        </div>

                                        <ScrollArea
                                            v-if="
                                                explainingQuestionId === item.question.id &&
                                                (isFetching || isStreaming || displayedExplanation || streamError)
                                            "
                                            type="auto"
                                            class="max-h-80 rounded-md border border-border bg-muted/50"
                                        >
                                            <div class="p-3 pr-4">
                                                <div
                                                    v-if="explanationServedFromCache && displayedExplanation"
                                                    class="mb-1.5 flex items-center"
                                                >
                                                    <Badge
                                                        variant="secondary"
                                                        class="h-4 px-1.5 text-[10px] font-medium"
                                                    >
                                                        Cached
                                                    </Badge>
                                                </div>
                                                <p
                                                    v-if="isFetching && !displayedExplanation"
                                                    class="text-xs text-muted-foreground"
                                                >
                                                    {{ tutorThinkingLabel }}
                                                </p>
                                                <p
                                                    v-else-if="streamError && !displayedExplanation"
                                                    class="text-xs text-destructive"
                                                >
                                                    {{ streamError }}
                                                </p>
                                                <MarkdownContent v-else :content="displayedExplanation" size="xs" />
                                            </div>
                                        </ScrollArea>
                                    </CardContent>
                                </Card>
                            </div>
                        </div>
                    </div>
                </div>
            </Transition>
        </div>
    </div>
</template>
