<script setup lang="ts">
import { Head, Link, usePage } from '@inertiajs/vue3';
import { useStream } from '@laravel/stream-vue';
import {
    ArrowLeft,
    ArrowRight,
    CheckCircle2,
    Heart,
    History,
    Moon,
    RefreshCw,
    RotateCcw,
    Send,
    Skull,
    SlidersHorizontal,
    Sparkles,
    Star,
    Sun,
    Swords,
    Timer,
    Trophy,
    Volume2,
    VolumeX,
    X,
    XCircle,
    Zap,
} from '@/components/icons';
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import MarkdownContent from '@/components/MarkdownContent.vue';
import BattleArena from '@/components/quiz/BattleArena.vue';
import MatchingQuestion from '@/components/quiz/MatchingQuestion.vue';
import MultipleSelectQuestion from '@/components/quiz/MultipleSelectQuestion.vue';
import ShortAnswerQuestion from '@/components/quiz/ShortAnswerQuestion.vue';
import SingleChoiceQuestion from '@/components/quiz/SingleChoiceQuestion.vue';
import TrueFalseQuestion from '@/components/quiz/TrueFalseQuestion.vue';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import {
    AlertDialog,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Kbd } from '@/components/ui/kbd';
import { Label } from '@/components/ui/label';
import { Progress } from '@/components/ui/progress';
import { ScrollArea } from '@/components/ui/scroll-area';
import { Separator } from '@/components/ui/separator';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet';
import { Switch } from '@/components/ui/switch';
import { useQuizBattleSettings } from '@/composables/useQuizBattleSettings';
import { useSwipeNavigation } from '@/composables/useSwipeNavigation';
import { useQuizSounds } from '@/composables/useQuizSounds';
import { useTheme } from '@/composables/useTheme';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { prepareStreamRequest, readBroadcastCsrfHeaders, readXsrfToken } from '@/lib/csrf';
import type { QuizAnswer, SessionQuizQuestion, ShuffledRightItem } from '@/lib/quiz';
import {
    buildExplainPayload,
    buildQuizSummaryPayload,
    isAnswerCorrect,
    matchingScoreSummary,
    questionTypeLabel,
    resolveCorrectIndices,
    resolveShortAnswerAccepted,
} from '@/lib/quiz';
import type { BattleRank, BattleStartingLives, BattleState } from '@/lib/quizBattle';
import {
    applyBattleAnswer,
    BATTLE_LIVES_OPTIONS,
    computeBattleRank,
    createBattleState,
    reconcileBattleState,
    resolveBattleSoundCue,
} from '@/lib/quizBattle';
import type {
    Deck,
    QuizQuestion,
    QuizQuestionType,
    QuizSessionLog,
    ShortAnswerGradeResponse,
    TutorChatMessage,
} from '@/types/gabay';

const props = defineProps<{
    deck: Deck;
    questions: QuizQuestion[];
    session_logs: QuizSessionLog[];
    quiz_mode?: 'all' | 'starred';
    starred_quiz_question_ids?: number[];
}>();

const tutorProviderLabel = 'AI';
const tutorHeading = 'AI Tutor';
const tutorThinkingLabel = 'Thinking…';

const page = usePage();
const { theme, toggleTheme } = useTheme();
const { soundEnabled, toggleSoundEnabled, playAnswerCue, playBattleCue } = useQuizSounds();
const { battleModeEnabled, battleStartingLives, setBattleModeEnabled, setBattleStartingLives } =
    useQuizBattleSettings();
const { notifyApiError } = useToast();

function parseUrlModeOverride(): 'battle' | 'practice' | null {
    const url = page.url || '';
    const queryIndex = url.indexOf('?');
    let rawMode: string | null = null;
    if (queryIndex !== -1) {
        const queryPart = url.slice(queryIndex + 1).split('#')[0];
        rawMode = new URLSearchParams(queryPart).get('mode');
    } else if (typeof window !== 'undefined') {
        rawMode = new URLSearchParams(window.location.search).get('mode');
    }
    if (rawMode === 'battle' || rawMode === 'practice') {
        return rawMode;
    }
    return null;
}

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
const examMode = ref(false);
const urlModeOverride = ref<'battle' | 'practice' | null>(parseUrlModeOverride());
const battleMode = ref(urlModeOverride.value === 'battle');
const activeBattleLives = ref<BattleStartingLives>(battleStartingLives.value);
const battleAnswerOrder = ref<number[]>([]);
const battleState = ref<BattleState>(
    createBattleState({
        questionCount: sessionQuestions.value.length,
        deckId: props.deck.id,
        maxLives: activeBattleLives.value,
    }),
);
const battleStartConfirmOpen = ref(false);
const draftBattleMode = ref(false);
const draftBattleLives = ref<BattleStartingLives>(3);
const battleCardShaking = ref(false);
let battleShakeTimerId: ReturnType<typeof setTimeout> | null = null;
let battleLivesOverriddenInSetup = false;
let hydratedBattlePreferenceApplied = false;
const timeLimitMinutes = ref(0);
const questionCountLimit = ref(0);
const selectedQuestionTypes = ref<QuizQuestionType[]>([
    'single_choice',
    'multiple_select',
    'true_false',
    'matching',
    'short_answer',
]);
const starredOnly = ref(props.quiz_mode === 'starred');
const starredQuestionIds = ref<Set<number>>(new Set(props.starred_quiz_question_ids ?? []));
const togglingStarId = ref<number | null>(null);
const setupDialogOpen = ref(false);
const submitExamConfirmOpen = ref(false);
const draftExamMode = ref(false);
const draftStarredOnly = ref(props.quiz_mode === 'starred');
const draftTimeLimitMinutes = ref(0);
const draftQuestionCountLimit = ref(0);
const draftSelectedTypes = ref<QuizQuestionType[]>([]);
const remainingSeconds = ref<number | null>(null);
const timedOut = ref(false);
let examTimerId: ReturnType<typeof setInterval> | null = null;

const availableQuestionTypes = computed<QuizQuestionType[]>(() => {
    const order: QuizQuestionType[] = ['single_choice', 'multiple_select', 'true_false', 'matching', 'short_answer'];
    const present = new Set(props.questions.map((q) => q.question_type));
    return order.filter((kind) => present.has(kind));
});

const formattedRemainingTime = computed(() => {
    if (remainingSeconds.value === null) return null;
    const mins = Math.floor(remainingSeconds.value / 60);
    const secs = remainingSeconds.value % 60;
    return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
});

const isTimerLow = computed(() => remainingSeconds.value !== null && remainingSeconds.value <= 60);
const isExamActive = computed(() => examMode.value && !finished.value);
const isBattleEnded = computed(() => battleMode.value && battleState.value.outcome !== 'ongoing');
const currentIndex = ref(0);
const answers = ref<Record<number, QuizAnswer>>({});
const draftMultipleByQuestion = ref<Record<number, number[]>>({});
const draftMatchesByQuestion = ref<Record<number, Record<number, number>>>({});
const activeMatchLeftByQuestion = ref<Record<number, number | null>>({});
const transitionDirection = ref<'forward' | 'backward'>('forward');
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
let tutorFollowupController: AbortController | null = null;
let gradeShortAnswerController: AbortController | null = null;

const gradingShortAnswerId = ref<number | null>(null);
const tutorFollowupsByQuestion = ref<Record<number, TutorChatMessage[]>>({});
const tutorFollowupInput = ref('');
const tutorFollowupStreaming = ref(false);
const tutorFollowupError = ref<string | null>(null);
const tutorQuickPrompts = ['Explain simpler', 'Give a concrete example', 'Common exam trap here?'];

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
    onBeforeSend: prepareStreamRequest,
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
    onBeforeSend: prepareStreamRequest,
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
const showPracticeFeedback = computed(() => !examMode.value && isAnswered.value);
const isCurrentCorrect = computed(
    () => currentQuestion.value !== null && isAnswerCorrect(currentQuestion.value, currentAnswer.value),
);

const draftMultipleSelection = computed<number[]>(() => {
    const q = currentQuestion.value;
    if (!q) return [];
    return draftMultipleByQuestion.value[q.id] ?? [];
});

const draftMatches = computed<Record<number, number>>(() => {
    const q = currentQuestion.value;
    if (!q) return {};
    return draftMatchesByQuestion.value[q.id] ?? {};
});

const activeMatchLeft = computed<number | null>(() => {
    const q = currentQuestion.value;
    if (!q || q.question_type !== 'matching' || q.matching_pairs.length === 0) return null;
    const saved = activeMatchLeftByQuestion.value[q.id];
    return saved !== undefined ? saved : 0;
});

const needsExplicitSubmit = computed(
    () =>
        currentQuestion.value?.question_type === 'multiple_select' ||
        currentQuestion.value?.question_type === 'matching',
);

const canSubmitDraft = computed(() => {
    const q = currentQuestion.value;
    if (!q || isAnswered.value || isBattleEnded.value) return false;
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
        !examMode.value &&
        currentQuestion.value !== null &&
        explainingQuestionId.value === currentQuestion.value.id &&
        (isFetching.value || isStreaming.value || Boolean(displayedExplanation.value) || Boolean(streamError.value)),
);

const answeredCount = computed(() => Object.keys(answers.value).length);

const effectiveTotalQuestions = computed(() => {
    if (battleMode.value && finished.value) {
        return answeredCount.value;
    }
    return sessionQuestions.value.length;
});

const correctCount = computed(
    () => sessionQuestions.value.filter((q) => isAnswerCorrect(q, answers.value[q.id])).length,
);

const wrongCount = computed(() => {
    if (finished.value) {
        return Math.max(0, effectiveTotalQuestions.value - correctCount.value);
    }
    return sessionQuestions.value.filter(
        (q) => answers.value[q.id] !== undefined && !isAnswerCorrect(q, answers.value[q.id]),
    ).length;
});

const missedQuestions = computed(() =>
    sessionQuestions.value.filter((q) => {
        const answer = answers.value[q.id];
        if ((!finished.value || battleMode.value) && answer === undefined) {
            return false;
        }
        return !isAnswerCorrect(q, answer);
    }),
);

const remainingCount = computed(() => Math.max(0, sessionQuestions.value.length - answeredCount.value));

const allAnswered = computed(
    () => sessionQuestions.value.length > 0 && answeredCount.value === sessionQuestions.value.length,
);

const firstUnansweredIndex = computed(() => sessionQuestions.value.findIndex((q) => answers.value[q.id] === undefined));

const canGoPrev = computed(() => !finished.value && currentIndex.value > 0);
const canGoNext = computed(() => !finished.value && currentIndex.value + 1 < sessionQuestions.value.length);
const canSwipeNext = computed(
    () =>
        canGoNext.value ||
        (!finished.value &&
            currentIndex.value + 1 === sessionQuestions.value.length &&
            (allAnswered.value || isBattleEnded.value)),
);

const questionTransitionName = computed(() =>
    transitionDirection.value === 'backward' ? 'question-slide-prev' : 'question-slide',
);

const progressPercent = computed(() => {
    if (sessionQuestions.value.length === 0) return 0;
    return Math.min(100, Math.round((answeredCount.value / sessionQuestions.value.length) * 100));
});

const scorePercent = computed(() => {
    const total = effectiveTotalQuestions.value;
    if (total === 0) return 0;
    return Math.round((correctCount.value / total) * 100);
});

const battleRank = computed<BattleRank>(() => computeBattleRank(battleState.value, scorePercent.value));

function battleRankBadgeClass(rank: BattleRank): string {
    if (rank === 'S') return 'border-warning-border bg-warning-subtle text-warning';
    if (rank === 'A') return 'border-accent-border bg-accent-tint text-primary';
    if (rank === 'B') return 'border-success-border bg-success-subtle text-success';
    return 'border-border bg-secondary text-muted-foreground';
}

const filteredBreakdownQuestions = computed(() => {
    if (breakdownFilter.value === 'missed') {
        return missedQuestions.value;
    }
    if (battleMode.value && finished.value) {
        return sessionQuestions.value.filter((q) => answers.value[q.id] !== undefined);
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

function clearBattleShakeTimer(): void {
    if (battleShakeTimerId !== null) {
        clearTimeout(battleShakeTimerId);
        battleShakeTimerId = null;
    }
}

function triggerBattleCardShake(): void {
    battleCardShaking.value = false;
    clearBattleShakeTimer();
    void nextTick(() => {
        battleCardShaking.value = true;
        battleShakeTimerId = setTimeout(() => {
            battleCardShaking.value = false;
            battleShakeTimerId = null;
        }, 400);
    });
}

function resetBattleState(): void {
    clearBattleShakeTimer();
    battleCardShaking.value = false;
    battleAnswerOrder.value = [];
    battleState.value = createBattleState({
        questionCount: sessionQuestions.value.length,
        deckId: props.deck.id,
        maxLives: activeBattleLives.value,
    });
}

function exitBattleToPractice(restartRun = false): void {
    battleMode.value = false;
    clearBattleShakeTimer();
    battleCardShaking.value = false;
    if (!urlModeOverride.value) {
        setBattleModeEnabled(false);
    }
    if (restartRun) {
        startQuizRun(props.questions, 'full');
    }
}

function confirmStartFreshBattle(): void {
    battleStartConfirmOpen.value = false;
    examMode.value = false;
    timeLimitMinutes.value = 0;
    battleMode.value = true;
    if (!urlModeOverride.value) {
        setBattleModeEnabled(true);
    }
    if (!battleLivesOverriddenInSetup) {
        activeBattleLives.value = battleStartingLives.value;
    }
    startQuizRun(props.questions, 'full');
}

function handleBattleQuickToggle(): void {
    hydratedBattlePreferenceApplied = true;

    if (battleMode.value) {
        exitBattleToPractice(finished.value);
        return;
    }

    if (answeredCount.value === 0 && !examMode.value && !finished.value) {
        battleMode.value = true;
        if (!urlModeOverride.value) {
            setBattleModeEnabled(true);
        }
        if (!battleLivesOverriddenInSetup) {
            activeBattleLives.value = battleStartingLives.value;
        }
        resetBattleState();
        return;
    }

    battleStartConfirmOpen.value = true;
}

function setDraftExamMode(enabled: boolean): void {
    draftExamMode.value = enabled;
    if (enabled) {
        draftBattleMode.value = false;
    }
}

function setDraftBattleMode(enabled: boolean): void {
    draftBattleMode.value = enabled;
    if (enabled) {
        draftExamMode.value = false;
    }
}

watch(battleStartingLives, (nextLives) => {
    if (!battleLivesOverriddenInSetup && answeredCount.value === 0 && !finished.value) {
        activeBattleLives.value = nextLives;
        if (battleMode.value) {
            resetBattleState();
        }
    }
});

function recordAnswer(question: SessionQuizQuestion, answer: QuizAnswer): void {
    if (!examMode.value && answers.value[question.id] !== undefined) return;
    if (isBattleEnded.value) return;

    answers.value[question.id] = answer;
    const correct = isAnswerCorrect(question, answer);

    if (battleMode.value && !examMode.value) {
        if (!battleAnswerOrder.value.includes(question.id)) {
            battleAnswerOrder.value = [...battleAnswerOrder.value, question.id];
        }
        const result = applyBattleAnswer(battleState.value, {
            questionId: question.id,
            isCorrect: correct,
        });
        if (result.applied) {
            battleState.value = result.state;
            if (result.events.some((event) => event.kind === 'player_hit')) {
                triggerBattleCardShake();
            }
            const cue = resolveBattleSoundCue(result.events);
            if (cue) {
                playBattleCue(cue);
            }
        }
    } else if (!examMode.value) {
        playAnswerCue(correct);
    }
}

function selectSingleOption(originalIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isBattleEnded.value || (!examMode.value && isAnswered.value)) return;
    if (q.question_type !== 'single_choice' && q.question_type !== 'true_false') return;
    recordAnswer(q, { kind: 'single', index: originalIndex });
}

function toggleMultipleOption(originalIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isBattleEnded.value || (!examMode.value && isAnswered.value) || q.question_type !== 'multiple_select') {
        return;
    }
    const current = draftMultipleByQuestion.value[q.id] ?? [];
    const next = current.includes(originalIndex)
        ? current.filter((idx) => idx !== originalIndex)
        : [...current, originalIndex];
    draftMultipleByQuestion.value[q.id] = next;

    if (examMode.value) {
        if (next.length > 0) {
            answers.value[q.id] = { kind: 'multiple', indices: [...new Set(next)].sort((a, b) => a - b) };
        } else {
            delete answers.value[q.id];
        }
    }
}

function selectMatchLeft(leftIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isBattleEnded.value || (!examMode.value && isAnswered.value) || q.question_type !== 'matching') return;
    if (leftIndex < 0 || leftIndex >= q.matching_pairs.length) return;
    activeMatchLeftByQuestion.value[q.id] = leftIndex;
}

function selectMatchRight(rightOriginalIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isBattleEnded.value || (!examMode.value && isAnswered.value) || q.question_type !== 'matching') return;

    const currentMatches = draftMatchesByQuestion.value[q.id] ?? {};
    const total = q.matching_pairs.length;
    let targetLeft = activeMatchLeft.value;
    if (targetLeft === null || targetLeft < 0 || targetLeft >= total) {
        targetLeft =
            Array.from({ length: total }, (_, idx) => idx).find((idx) => currentMatches[idx] === undefined) ?? 0;
    }

    const next: Record<number, number> = {};
    for (const [leftStr, rightVal] of Object.entries(currentMatches)) {
        if (rightVal !== rightOriginalIndex) {
            next[Number(leftStr)] = rightVal;
        }
    }
    next[targetLeft] = rightOriginalIndex;
    draftMatchesByQuestion.value[q.id] = next;

    if (examMode.value) {
        if (Object.keys(next).length === total) {
            answers.value[q.id] = {
                kind: 'matching',
                matches: Array.from({ length: total }, (_, idx) => next[idx]),
            };
        } else {
            delete answers.value[q.id];
        }
    }

    let nextActive: number | null = null;
    for (let offset = 1; offset <= total; offset += 1) {
        const candidate = (targetLeft + offset) % total;
        if (next[candidate] === undefined) {
            nextActive = candidate;
            break;
        }
    }
    activeMatchLeftByQuestion.value[q.id] = nextActive;
}

function unmatchLeft(leftIndex: number): void {
    const q = currentQuestion.value;
    if (!q || isBattleEnded.value || (!examMode.value && isAnswered.value) || q.question_type !== 'matching') return;
    const next = { ...draftMatchesByQuestion.value[q.id] };
    delete next[leftIndex];
    draftMatchesByQuestion.value[q.id] = next;
    activeMatchLeftByQuestion.value[q.id] = leftIndex;
    if (examMode.value) {
        delete answers.value[q.id];
    }
}

function clearMatches(): void {
    const q = currentQuestion.value;
    if (!q || isBattleEnded.value || (!examMode.value && isAnswered.value) || q.question_type !== 'matching') return;
    draftMatchesByQuestion.value[q.id] = {};
    activeMatchLeftByQuestion.value[q.id] = q.matching_pairs.length > 0 ? 0 : null;
    if (examMode.value) {
        delete answers.value[q.id];
    }
}

function submitShortAnswer(text: string): void {
    const q = currentQuestion.value;
    if (!q || isBattleEnded.value || (!examMode.value && isAnswered.value)) return;
    recordAnswer(q, { kind: 'short_answer', text });
}

async function gradeShortAnswerWithAi(question: SessionQuizQuestion): Promise<void> {
    const answer = answers.value[question.id];
    if (!answer || answer.kind !== 'short_answer' || gradingShortAnswerId.value === question.id) {
        return;
    }

    const wasCorrect = isAnswerCorrect(question, answer);
    const runId = quizRunId.value;
    gradeShortAnswerController?.abort();
    const controller = new AbortController();
    gradeShortAnswerController = controller;
    gradingShortAnswerId.value = question.id;

    try {
        const res = await fetch(`/quiz-questions/${question.id}/grades`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
            signal: controller.signal,
            body: JSON.stringify({
                submitted_text: answer.text,
            }),
        });

        if (!res.ok) {
            throw new Error(await extractResponseErrorMessage(res, 'Could not semantically grade answer.'));
        }

        const graded = (await res.json()) as ShortAnswerGradeResponse;
        if (controller.signal.aborted || quizRunId.value !== runId) return;

        answers.value[question.id] = {
            kind: 'short_answer',
            text: answer.text,
            aiGradedCorrect: graded.is_correct,
            aiFeedback: graded.feedback,
            gradedBy: graded.graded_by,
        };
        if (battleMode.value && !examMode.value) {
            if (!battleAnswerOrder.value.includes(question.id)) {
                battleAnswerOrder.value = [...battleAnswerOrder.value, question.id];
            }
            const questionById = new Map(sessionQuestions.value.map((q) => [q.id, q]));
            const history = battleAnswerOrder.value
                .map((qId) => {
                    const target = questionById.get(qId);
                    const recorded = answers.value[qId];
                    if (!target || recorded === undefined) return null;
                    return {
                        questionId: qId,
                        isCorrect: isAnswerCorrect(target, recorded),
                    };
                })
                .filter((entry): entry is { questionId: number; isCorrect: boolean } => entry !== null);

            const changed = wasCorrect !== graded.is_correct;
            const nextState = reconcileBattleState({
                questionCount: sessionQuestions.value.length,
                deckId: props.deck.id,
                maxLives: activeBattleLives.value,
                history,
                actionSequence: battleState.value.lastActionSequence + (changed ? 1 : 0),
            });
            battleState.value = nextState;

            if (changed) {
                const cue = resolveBattleSoundCue(nextState.lastEvents);
                if (cue) {
                    playBattleCue(cue);
                }
            }
        } else if (!examMode.value) {
            playAnswerCue(graded.is_correct);
        }
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') return;
        const message = parseUnknownErrorMessage(err, 'Semantic grading failed.');
        notifyApiError(message, {
            fallbackTitle: 'AI grading failed',
            key: 'quiz-short-answer-grade',
        });
    } finally {
        if (gradeShortAnswerController === controller) {
            gradeShortAnswerController = null;
            gradingShortAnswerId.value = null;
        }
    }
}

function submitCurrentDraft(): void {
    const q = currentQuestion.value;
    if (!q || isBattleEnded.value || isAnswered.value) return;

    if (q.question_type === 'multiple_select') {
        if (draftMultipleSelection.value.length === 0) return;
        const indices = [...new Set(draftMultipleSelection.value)].sort((a, b) => a - b);
        recordAnswer(q, { kind: 'multiple', indices });
        return;
    }

    if (q.question_type === 'matching') {
        const total = q.matching_pairs.length;
        if (Object.keys(draftMatches.value).length !== total) return;
        const matches = Array.from({ length: total }, (_, idx) => draftMatches.value[idx]);
        recordAnswer(q, { kind: 'matching', matches });
    }
}

async function saveSessionLog(): Promise<void> {
    if (savingSession.value || sessionQuestions.value.length === 0) return;

    const loggedTotal = battleMode.value ? answeredCount.value : sessionQuestions.value.length;
    if (loggedTotal === 0) return;
    const loggedCorrect = correctCount.value;
    const loggedWrong = Math.max(0, loggedTotal - loggedCorrect);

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
                total_questions: loggedTotal,
                correct_count: loggedCorrect,
                wrong_count: loggedWrong,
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

const {
    targetRef: swipeTarget,
    isDragging,
    swipeIntent,
    isBlockedIntent,
    willCommit,
    dragStyle,
    resetDrag,
} = useSwipeNavigation({
    canPrev: canGoPrev,
    canNext: canSwipeNext,
    disabled: () => finished.value || sessionQuestions.value.length <= 1,
    onPrev: () => prevQuestion(true),
    onNext: () => nextQuestion(true),
});

function resetActiveTutorStream(): void {
    cancel();
    clearData();
    tutorFollowupController?.abort();
    tutorFollowupController = null;
    tutorFollowupStreaming.value = false;
    tutorFollowupError.value = null;
    streamError.value = null;
    activeCachedExplanation.value = null;
    explanationServedFromCache.value = false;
    activeExplanationCacheKey.value = null;
    explainingQuestionId.value = null;
}

function prevQuestion(fromSwipe = false): void {
    if (!canGoPrev.value) return;
    if (!fromSwipe) {
        resetDrag();
    }
    resetActiveTutorStream();
    transitionDirection.value = 'backward';
    currentIndex.value -= 1;
}

function stopExamTimer(): void {
    if (examTimerId !== null) {
        clearInterval(examTimerId);
        examTimerId = null;
    }
}

function startExamTimer(minutes: number): void {
    stopExamTimer();
    timedOut.value = false;
    if (minutes <= 0) {
        remainingSeconds.value = null;
        return;
    }
    remainingSeconds.value = Math.round(minutes * 60);
    examTimerId = setInterval(() => {
        if (remainingSeconds.value === null || finished.value) {
            stopExamTimer();
            return;
        }
        if (remainingSeconds.value <= 1) {
            remainingSeconds.value = 0;
            timedOut.value = true;
            stopExamTimer();
            finishQuiz(true);
            return;
        }
        remainingSeconds.value -= 1;
    }, 1000);
}

function finishQuiz(force = false): void {
    if (finished.value || (!force && !allAnswered.value)) return;
    stopExamTimer();
    submitExamConfirmOpen.value = false;
    resetDrag();
    resetActiveTutorStream();
    finished.value = true;
    breakdownFilter.value = 'all';
    void saveSessionLog();
}

function requestSubmitExam(): void {
    if (finished.value) return;
    if (remainingCount.value > 0) {
        submitExamConfirmOpen.value = true;
        return;
    }
    finishQuiz(true);
}

function goToFirstUnanswered(): void {
    const targetIdx = firstUnansweredIndex.value;
    if (finished.value || targetIdx === -1) return;
    resetDrag();
    resetActiveTutorStream();
    transitionDirection.value = targetIdx < currentIndex.value ? 'backward' : 'forward';
    currentIndex.value = targetIdx;
}

function nextQuestion(fromSwipe = false): void {
    if (finished.value) return;

    if (currentIndex.value + 1 < sessionQuestions.value.length) {
        if (!fromSwipe) {
            resetDrag();
        }
        resetActiveTutorStream();
        transitionDirection.value = 'forward';
        currentIndex.value += 1;
    } else if (!examMode.value && (allAnswered.value || isBattleEnded.value)) {
        finishQuiz(isBattleEnded.value);
    } else if (!fromSwipe && isAnswered.value && !examMode.value) {
        goToFirstUnanswered();
    }
}

function startQuizRun(sourceQuestions: QuizQuestion[], mode: 'full' | 'missed'): void {
    stopExamTimer();
    sessionSaveController?.abort();
    sessionSaveController = null;
    savingSession.value = false;
    quizRunId.value += 1;
    sessionMode.value = mode;
    timedOut.value = false;
    submitExamConfirmOpen.value = false;

    const pool =
        mode === 'full' && starredOnly.value
            ? sourceQuestions.filter((q) => starredQuestionIds.value.has(q.id))
            : sourceQuestions;

    const filteredByType =
        mode === 'missed' ? pool : pool.filter((q) => selectedQuestionTypes.value.includes(q.question_type));
    const built = buildSessionQuestions(filteredByType.length > 0 ? filteredByType : pool, true);
    sessionQuestions.value =
        mode === 'full' && questionCountLimit.value > 0 ? built.slice(0, questionCountLimit.value) : built;

    answers.value = {};
    draftMultipleByQuestion.value = {};
    draftMatchesByQuestion.value = {};
    activeMatchLeftByQuestion.value = {};
    if (!battleLivesOverriddenInSetup) {
        activeBattleLives.value = battleStartingLives.value;
    }
    resetBattleState();
    transitionDirection.value = 'forward';
    currentIndex.value = 0;
    resetDrag();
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
    tutorFollowupsByQuestion.value = {};
    tutorFollowupInput.value = '';
    tutorFollowupController?.abort();
    tutorFollowupController = null;
    tutorFollowupStreaming.value = false;
    tutorFollowupError.value = null;
    gradeShortAnswerController?.abort();
    gradeShortAnswerController = null;
    gradingShortAnswerId.value = null;
    cancel();
    clearData();
    cancelSummary();
    clearSummaryData();

    if (mode === 'full' && (examMode.value || timeLimitMinutes.value > 0)) {
        startExamTimer(timeLimitMinutes.value);
    } else {
        remainingSeconds.value = null;
    }
}

function openSetupDialog(): void {
    draftExamMode.value = examMode.value;
    draftBattleMode.value = battleMode.value;
    draftBattleLives.value = activeBattleLives.value;
    draftStarredOnly.value = starredOnly.value;
    draftTimeLimitMinutes.value = timeLimitMinutes.value;
    draftQuestionCountLimit.value = questionCountLimit.value;
    draftSelectedTypes.value = availableQuestionTypes.value.filter((t) => selectedQuestionTypes.value.includes(t));
    if (draftSelectedTypes.value.length === 0) {
        draftSelectedTypes.value = [...availableQuestionTypes.value];
    }
    setupDialogOpen.value = true;
}

function toggleDraftQuestionType(kind: QuizQuestionType): void {
    if (draftSelectedTypes.value.includes(kind)) {
        if (draftSelectedTypes.value.length <= 1) return;
        draftSelectedTypes.value = draftSelectedTypes.value.filter((t) => t !== kind);
    } else {
        draftSelectedTypes.value = [...draftSelectedTypes.value, kind];
    }
}

function applyQuizSetup(): void {
    hydratedBattlePreferenceApplied = true;
    const nextBattleMode = draftBattleMode.value;
    const nextExamMode = nextBattleMode ? false : draftExamMode.value;
    examMode.value = nextExamMode;
    battleMode.value = nextBattleMode;
    if (nextBattleMode) {
        battleLivesOverriddenInSetup = true;
        activeBattleLives.value = draftBattleLives.value;
        setBattleStartingLives(draftBattleLives.value);
    }
    if (!urlModeOverride.value) {
        setBattleModeEnabled(nextBattleMode);
    }
    starredOnly.value = draftStarredOnly.value && starredQuestionIds.value.size > 0;
    timeLimitMinutes.value = Math.max(0, Math.min(180, Number(draftTimeLimitMinutes.value) || 0));
    questionCountLimit.value = Math.max(0, Number(draftQuestionCountLimit.value) || 0);
    selectedQuestionTypes.value =
        draftSelectedTypes.value.length > 0 ? [...draftSelectedTypes.value] : [...availableQuestionTypes.value];
    setupDialogOpen.value = false;
    startQuizRun(props.questions, 'full');
}

async function toggleQuestionStar(questionId: number): Promise<void> {
    if (togglingStarId.value === questionId) return;
    const wasStarred = starredQuestionIds.value.has(questionId);
    const next = new Set(starredQuestionIds.value);
    if (wasStarred) next.delete(questionId);
    else next.add(questionId);
    starredQuestionIds.value = next;
    togglingStarId.value = questionId;

    try {
        const response = await fetch(`/quiz-questions/${questionId}/star`, {
            method: wasStarred ? 'DELETE' : 'POST',
            headers: {
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
        });
        if (!response.ok) {
            throw new Error(await extractResponseErrorMessage(response, 'Could not update star.'));
        }
    } catch (err) {
        const reverted = new Set(starredQuestionIds.value);
        if (wasStarred) reverted.add(questionId);
        else reverted.delete(questionId);
        starredQuestionIds.value = reverted;
        notifyApiError(parseUnknownErrorMessage(err, 'Could not update star.'), {
            fallbackTitle: 'Star update failed',
        });
    } finally {
        togglingStarId.value = null;
    }
}

function retakeFullQuiz(): void {
    startQuizRun(props.questions, 'full');
}

function retakeMissedQuestions(): void {
    const missedIds = new Set(missedQuestions.value.map((q) => q.id));
    if (missedIds.size === 0) return;

    const subset = props.questions.filter((q) => missedIds.has(q.id));
    if (subset.length === 0) return;

    examMode.value = false;
    timeLimitMinutes.value = 0;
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

    if (question.question_type === 'short_answer') {
        const text = answer?.kind === 'short_answer' ? answer.text.trim().toLowerCase() : '';
        const aiFlag =
            answer?.kind === 'short_answer' && typeof answer.aiGradedCorrect === 'boolean'
                ? String(answer.aiGradedCorrect)
                : 'auto';
        return `${question.id}:short_answer:${text}:${aiFlag}`;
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
    tutorFollowupController?.abort();
    tutorFollowupController = null;
    tutorFollowupStreaming.value = false;
    tutorFollowupError.value = null;
    explainingQuestionId.value = null;
    streamError.value = null;
    activeCachedExplanation.value = null;
    explanationServedFromCache.value = false;
    activeExplanationCacheKey.value = null;
    clearData();
}

const currentTutorFollowups = computed<TutorChatMessage[]>(() => {
    const q = currentQuestion.value;
    if (!q) return [];
    return tutorFollowupsByQuestion.value[q.id] ?? [];
});

async function sendTutorFollowup(promptText?: string): Promise<void> {
    const q = currentQuestion.value;
    if (!q || tutorFollowupStreaming.value) return;

    const text = (promptText ?? tutorFollowupInput.value).trim();
    if (!text) return;

    const existing = tutorFollowupsByQuestion.value[q.id] ?? [];
    const priorHistory = existing.filter((msg) => msg.content.trim().length > 0).slice(-12);

    if (!promptText) {
        tutorFollowupInput.value = '';
    }

    tutorFollowupError.value = null;
    tutorFollowupController?.abort();
    const controller = new AbortController();
    tutorFollowupController = controller;
    tutorFollowupStreaming.value = true;

    const nextMessages: TutorChatMessage[] = [
        ...existing,
        { role: 'user', content: text },
        { role: 'assistant', content: '' },
    ];
    tutorFollowupsByQuestion.value = {
        ...tutorFollowupsByQuestion.value,
        [q.id]: nextMessages,
    };
    const assistantIndex = nextMessages.length - 1;

    try {
        const answerPayload = buildExplainPayload(q, answers.value[q.id]);
        const response = await fetch(`/quiz-questions/${q.id}/tutor-followups`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json, text/markdown, text/plain',
                'X-Requested-With': 'XMLHttpRequest',
                ...readBroadcastCsrfHeaders(),
            },
            signal: controller.signal,
            body: JSON.stringify({
                ...answerPayload,
                initial_explanation: displayedExplanation.value || null,
                history: priorHistory,
                message: text,
            }),
        });

        if (!response.ok) {
            throw new Error(await extractResponseErrorMessage(response, 'Could not get AI tutor reply.'));
        }

        const reader = response.body?.getReader();
        if (!reader) {
            const fullText = await response.text();
            const list = [...(tutorFollowupsByQuestion.value[q.id] ?? [])];
            if (list[assistantIndex]) {
                list[assistantIndex] = { role: 'assistant', content: fullText };
                tutorFollowupsByQuestion.value = { ...tutorFollowupsByQuestion.value, [q.id]: list };
            }
            return;
        }

        const decoder = new TextDecoder();
        let accumulated = '';
        while (true) {
            const { done, value } = await reader.read();
            if (done) break;
            if (controller.signal.aborted) return;
            accumulated += decoder.decode(value, { stream: true });
            const list = [...(tutorFollowupsByQuestion.value[q.id] ?? [])];
            if (list[assistantIndex]) {
                list[assistantIndex] = { role: 'assistant', content: accumulated };
                tutorFollowupsByQuestion.value = { ...tutorFollowupsByQuestion.value, [q.id]: list };
            }
        }
        accumulated += decoder.decode();
        if (accumulated.length > 0) {
            const list = [...(tutorFollowupsByQuestion.value[q.id] ?? [])];
            if (list[assistantIndex]) {
                list[assistantIndex] = { role: 'assistant', content: accumulated };
                tutorFollowupsByQuestion.value = { ...tutorFollowupsByQuestion.value, [q.id]: list };
            }
        }
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') return;
        const message = parseUnknownErrorMessage(err, 'Could not load AI tutor reply.');
        tutorFollowupError.value = message;
        const list = [...(tutorFollowupsByQuestion.value[q.id] ?? [])];
        if (list[assistantIndex]?.content.trim() === '') {
            list.splice(assistantIndex, 1);
            tutorFollowupsByQuestion.value = { ...tutorFollowupsByQuestion.value, [q.id]: list };
        }
        notifyApiError(message, {
            fallbackTitle: 'AI tutor failed',
            key: 'quiz-tutor-followup',
        });
    } finally {
        if (tutorFollowupController === controller) {
            tutorFollowupController = null;
            tutorFollowupStreaming.value = false;
        }
    }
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

    if (answer.kind === 'short_answer') {
        return answer.text.trim() || 'Unanswered';
    }

    const summary = matchingScoreSummary(question, answer);
    return summary ? `${summary.matchedCorrect} of ${summary.total} pairs matched correctly` : 'Submitted';
}

function formatCorrectAnswerSummary(question: SessionQuizQuestion): string {
    if (question.question_type === 'matching') {
        return question.matching_pairs.map((pair) => `${pair.left} -> ${pair.right}`).join(' · ');
    }

    if (question.question_type === 'short_answer') {
        return resolveShortAnswerAccepted(question).join(' · ');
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

    if (event.key === 'ArrowLeft') {
        if (canGoPrev.value) {
            event.preventDefault();
            prevQuestion();
        }
        return;
    }

    if (event.key === 'ArrowRight') {
        if (canSwipeNext.value) {
            event.preventDefault();
            nextQuestion();
        }
        return;
    }

    if (isBattleEnded.value) {
        if (event.key === 'Enter') {
            event.preventDefault();
            finishQuiz(true);
        } else if (isAnswered.value && keyMatchesExplain(event) && !isFetching.value && !isStreaming.value) {
            event.preventDefault();
            void explainWithAi(q);
        }
        return;
    }

    if (examMode.value || !isAnswered.value) {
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
            } else if (!examMode.value && event.key === 'Enter' && canSubmitDraft.value) {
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
        } else if (
            !examMode.value &&
            event.key === 'Enter' &&
            q.question_type === 'multiple_select' &&
            canSubmitDraft.value
        ) {
            event.preventDefault();
            submitCurrentDraft();
        } else if (examMode.value && event.key === 'Enter') {
            event.preventDefault();
            if (canGoNext.value) {
                nextQuestion();
            } else {
                requestSubmitExam();
            }
        }
        return;
    }

    if (event.key === 'Enter') {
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

onMounted(async () => {
    window.addEventListener('keydown', handleKeydown);
    await nextTick();
    if (hydratedBattlePreferenceApplied) return;
    hydratedBattlePreferenceApplied = true;

    if (!battleLivesOverriddenInSetup && answeredCount.value === 0) {
        activeBattleLives.value = battleStartingLives.value;
    }

    if (urlModeOverride.value === 'battle') {
        examMode.value = false;
        battleMode.value = true;
        if (answeredCount.value === 0) {
            resetBattleState();
        }
    } else if (urlModeOverride.value === 'practice') {
        battleMode.value = false;
    } else if (battleModeEnabled.value && !examMode.value && answeredCount.value === 0 && !finished.value) {
        battleMode.value = true;
        resetBattleState();
    }
});
onBeforeUnmount(() => {
    window.removeEventListener('keydown', handleKeydown);
    clearBattleShakeTimer();
    stopExamTimer();
    cancel();
    cancelSummary();
    tutorFollowupController?.abort();
    tutorFollowupController = null;
    gradeShortAnswerController?.abort();
    gradeShortAnswerController = null;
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
                            v-else-if="examMode && sessionQuestions.length > 0"
                            variant="info"
                            class="hidden shrink-0 text-[11px] sm:inline-flex"
                        >
                            Exam Mode
                        </Badge>
                        <Badge
                            v-else-if="battleMode && sessionQuestions.length > 0"
                            variant="tint"
                            class="hidden shrink-0 text-[11px] sm:inline-flex"
                        >
                            Battle Mode
                        </Badge>
                        <Badge
                            v-if="starredOnly && sessionQuestions.length > 0"
                            variant="warning"
                            class="hidden shrink-0 text-[11px] sm:inline-flex"
                        >
                            Starred Only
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
                    <Badge
                        v-if="!finished && formattedRemainingTime !== null"
                        :variant="isTimerLow ? 'destructive' : 'outline'"
                        class="font-mono text-xs"
                    >
                        <Timer class="size-3.5" />
                        {{ formattedRemainingTime }}
                    </Badge>

                    <template v-if="sessionQuestions.length > 0">
                        <template v-if="isExamActive">
                            <Badge variant="secondary" class="font-mono">
                                {{ answeredCount }} / {{ sessionQuestions.length }} answered
                            </Badge>
                        </template>
                        <template v-else>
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
                    </template>

                    <Button
                        v-if="props.questions.length > 0"
                        type="button"
                        variant="outline"
                        size="sm"
                        class="h-7 gap-1 px-2 text-xs sm:gap-1.5 sm:px-2.5"
                        title="Configure quiz mode, timer, and question types"
                        @click="openSetupDialog"
                    >
                        <SlidersHorizontal />
                        <span class="hidden md:inline">Setup</span>
                    </Button>

                    <Button
                        v-if="props.questions.length > 0"
                        type="button"
                        variant="outline"
                        size="sm"
                        class="h-7 gap-1 px-2 text-xs sm:gap-1.5 sm:px-2.5"
                        :class="
                            battleMode
                                ? 'border-accent-border bg-accent-tint text-primary hover:bg-accent-tint/80 hover:text-primary'
                                : ''
                        "
                        :aria-pressed="battleMode"
                        :aria-label="battleMode ? 'Turn off Monster Battle Mode' : 'Turn on Monster Battle Mode'"
                        :title="
                            battleMode ? 'Battle Mode on (click to switch to Practice)' : 'Turn on Monster Battle Mode'
                        "
                        @click="handleBattleQuickToggle"
                    >
                        <Swords class="size-3.5" />
                        <span class="hidden md:inline">Battle</span>
                    </Button>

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
                        :aria-label="soundEnabled ? 'Mute quiz sound cues' : 'Enable quiz sound cues'"
                        :aria-pressed="soundEnabled"
                        :title="soundEnabled ? 'Sound cues on (click to mute)' : 'Sound cues muted (click to enable)'"
                        @click="toggleSoundEnabled"
                    >
                        <Transition name="icon-swap" mode="out-in">
                            <Volume2 v-if="soundEnabled" key="sound-on" />
                            <VolumeX v-else key="sound-off" class="text-muted-foreground" />
                        </Transition>
                    </Button>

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
                    <div
                        ref="swipeTarget"
                        class="flex min-w-0 flex-col gap-3 touch-pan-y"
                        :class="isDragging ? 'cursor-grabbing select-none' : ''"
                    >
                        <BattleArena v-if="battleMode" :state="battleState" />
                        <Card
                            class="relative flex flex-1 flex-col justify-between gap-0 overflow-hidden py-0 shadow-xs"
                            :class="battleCardShaking ? 'battle-card-shake' : ''"
                        >
                            <Transition name="reveal-fade">
                                <div
                                    v-if="isDragging && swipeIntent === 'prev'"
                                    class="pointer-events-none absolute top-4 left-4 z-20 inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-medium shadow-sm backdrop-blur-sm transition-colors"
                                    :class="
                                        isBlockedIntent
                                            ? 'border-border bg-muted/90 text-muted-foreground'
                                            : willCommit
                                              ? 'border-primary bg-primary text-primary-foreground'
                                              : 'border-border bg-card/95 text-foreground'
                                    "
                                >
                                    <ArrowLeft class="size-3.5" />
                                    <span>{{ canGoPrev ? 'Previous' : 'First question' }}</span>
                                </div>
                            </Transition>

                            <Transition name="reveal-fade">
                                <div
                                    v-if="isDragging && swipeIntent === 'next'"
                                    class="pointer-events-none absolute top-4 right-4 z-20 inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-medium shadow-sm backdrop-blur-sm transition-colors"
                                    :class="
                                        isBlockedIntent
                                            ? 'border-border bg-muted/90 text-muted-foreground'
                                            : willCommit
                                              ? 'border-primary bg-primary text-primary-foreground'
                                              : 'border-border bg-card/95 text-foreground'
                                    "
                                >
                                    <span>
                                        {{
                                            canGoNext
                                                ? 'Next'
                                                : isBattleEnded
                                                  ? 'Battle Results'
                                                  : allAnswered
                                                    ? 'Score Breakdown'
                                                    : 'Last question'
                                        }}
                                    </span>
                                    <ArrowRight class="size-3.5" />
                                </div>
                            </Transition>

                            <!-- Question Stem + Adaptive Interactive Body -->
                            <CardContent class="flex flex-1 flex-col justify-center gap-4 p-4 sm:gap-5 sm:p-7 lg:p-8">
                                <div :style="dragStyle">
                                    <Transition :name="questionTransitionName" mode="out-in" @after-leave="resetDrag">
                                        <div :key="`${currentQuestion.id}-${quizRunId}`" class="flex flex-col gap-5">
                                            <div class="flex flex-col gap-2">
                                                <div
                                                    class="flex flex-wrap items-center justify-between gap-2 text-xs font-medium text-muted-foreground"
                                                >
                                                    <div class="flex items-center gap-2">
                                                        <span class="uppercase tracking-wider">
                                                            Question {{ currentIndex + 1 }} of
                                                            {{ sessionQuestions.length }}
                                                        </span>
                                                        <Badge variant="secondary" class="text-[11px]">
                                                            {{ questionTypeLabel(currentQuestion.question_type) }}
                                                        </Badge>
                                                        <Badge
                                                            v-if="currentQuestion.source_citation"
                                                            variant="outline"
                                                            class="text-[11px] font-normal"
                                                        >
                                                            From {{ currentQuestion.source_citation }}
                                                        </Badge>
                                                    </div>
                                                    <div class="flex items-center gap-2">
                                                        <span class="font-mono">{{ progressPercent }}% completed</span>
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon-xs"
                                                            class="size-6"
                                                            :class="
                                                                starredQuestionIds.has(currentQuestion.id)
                                                                    ? 'text-warning hover:text-warning/80'
                                                                    : 'text-muted-foreground hover:text-foreground'
                                                            "
                                                            :aria-label="
                                                                starredQuestionIds.has(currentQuestion.id)
                                                                    ? 'Unstar question'
                                                                    : 'Star question'
                                                            "
                                                            :aria-pressed="starredQuestionIds.has(currentQuestion.id)"
                                                            @click="toggleQuestionStar(currentQuestion.id)"
                                                        >
                                                            <Star
                                                                class="size-3.5"
                                                                :class="
                                                                    starredQuestionIds.has(currentQuestion.id)
                                                                        ? 'fill-current'
                                                                        : ''
                                                                "
                                                            />
                                                        </Button>
                                                    </div>
                                                </div>
                                                <MarkdownContent
                                                    :content="currentQuestion.question"
                                                    size="lg"
                                                    :inline="true"
                                                    class="text-lg leading-snug font-semibold tracking-tight sm:text-xl lg:text-2xl"
                                                />
                                            </div>

                                            <Alert
                                                v-if="isBattleEnded && !isAnswered"
                                                :variant="battleState.outcome === 'victory' ? 'success' : 'warning'"
                                                class="py-2.5"
                                            >
                                                <AlertDescription class="text-xs">
                                                    {{
                                                        battleState.outcome === 'victory'
                                                            ? 'Battle Victory! Answering is locked for this wave — view your battle results or browse questions you already answered.'
                                                            : 'Battle ended in defeat. View your battle results, or continue in Practice to answer remaining questions.'
                                                    }}
                                                </AlertDescription>
                                            </Alert>

                                            <div
                                                :class="
                                                    isBattleEnded && !isAnswered ? 'pointer-events-none opacity-65' : ''
                                                "
                                                :inert="isBattleEnded && !isAnswered ? true : undefined"
                                            >
                                                <MultipleSelectQuestion
                                                    v-if="currentQuestion.question_type === 'multiple_select'"
                                                    :question="currentQuestion"
                                                    :draft-selection="draftMultipleSelection"
                                                    :submitted-indices="
                                                        currentAnswer?.kind === 'multiple'
                                                            ? currentAnswer.indices
                                                            : undefined
                                                    "
                                                    :is-answered="isAnswered"
                                                    :hide-feedback="examMode"
                                                    @toggle="toggleMultipleOption"
                                                />

                                                <TrueFalseQuestion
                                                    v-else-if="currentQuestion.question_type === 'true_false'"
                                                    :question="currentQuestion"
                                                    :selected-index="
                                                        currentAnswer?.kind === 'single'
                                                            ? currentAnswer.index
                                                            : undefined
                                                    "
                                                    :is-answered="isAnswered"
                                                    :hide-feedback="examMode"
                                                    @select="selectSingleOption"
                                                />

                                                <MatchingQuestion
                                                    v-else-if="currentQuestion.question_type === 'matching'"
                                                    :question="currentQuestion"
                                                    :draft-matches="draftMatches"
                                                    :active-left-index="activeMatchLeft"
                                                    :submitted-matches="
                                                        currentAnswer?.kind === 'matching'
                                                            ? currentAnswer.matches
                                                            : undefined
                                                    "
                                                    :is-answered="isAnswered"
                                                    :hide-feedback="examMode"
                                                    @select-left="selectMatchLeft"
                                                    @select-right="selectMatchRight"
                                                    @unmatch-left="unmatchLeft"
                                                    @clear-all="clearMatches"
                                                />

                                                <ShortAnswerQuestion
                                                    v-else-if="currentQuestion.question_type === 'short_answer'"
                                                    :question="currentQuestion"
                                                    :answer="currentAnswer"
                                                    :is-answered="isAnswered"
                                                    :hide-feedback="examMode"
                                                    :grading-ai="gradingShortAnswerId === currentQuestion.id"
                                                    @submit="submitShortAnswer"
                                                    @grade-with-ai="gradeShortAnswerWithAi(currentQuestion)"
                                                />

                                                <SingleChoiceQuestion
                                                    v-else
                                                    :question="currentQuestion"
                                                    :selected-index="
                                                        currentAnswer?.kind === 'single'
                                                            ? currentAnswer.index
                                                            : undefined
                                                    "
                                                    :is-answered="isAnswered"
                                                    :hide-feedback="examMode"
                                                    @select="selectSingleOption"
                                                />
                                            </div>

                                            <!-- Compact Inline Rationale Feedback -->
                                            <Transition name="reveal-fade">
                                                <Alert
                                                    v-if="showPracticeFeedback"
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
                                                        <MarkdownContent
                                                            :content="currentQuestion.rationale"
                                                            size="sm"
                                                        />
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
                                </div>
                            </CardContent>

                            <!-- Compact Sticky-feel Action Footer -->
                            <CardFooter
                                class="flex flex-col gap-3 border-t border-border bg-muted/35 px-4 py-3 sm:flex-row sm:flex-wrap sm:items-center sm:justify-between sm:px-7 sm:py-3.5"
                            >
                                <div class="hidden items-center gap-3 text-xs text-muted-foreground sm:flex">
                                    <template v-if="isBattleEnded">
                                        <span class="inline-flex items-center gap-1.5"> <Kbd>Enter</Kbd> results </span>
                                        <span v-if="isAnswered" class="inline-flex items-center gap-1.5">
                                            <Kbd>E</Kbd> explain
                                        </span>
                                        <span
                                            v-if="sessionQuestions.length > 1"
                                            class="inline-flex items-center gap-1.5"
                                        >
                                            <Kbd>←</Kbd><Kbd>→</Kbd> navigate
                                        </span>
                                    </template>
                                    <template v-else-if="!isAnswered">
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
                                        <span
                                            v-if="sessionQuestions.length > 1"
                                            class="inline-flex items-center gap-1.5"
                                        >
                                            <Kbd>←</Kbd><Kbd>→</Kbd> navigate
                                        </span>
                                    </template>
                                    <template v-else>
                                        <span class="inline-flex items-center gap-1.5"> <Kbd>Enter</Kbd> next </span>
                                        <span class="inline-flex items-center gap-1.5"> <Kbd>E</Kbd> explain </span>
                                        <span
                                            v-if="sessionQuestions.length > 1"
                                            class="inline-flex items-center gap-1.5"
                                        >
                                            <Kbd>←</Kbd><Kbd>→</Kbd> navigate
                                        </span>
                                    </template>
                                </div>

                                <div
                                    class="flex w-full flex-wrap items-center justify-between gap-2 sm:ml-auto sm:w-auto sm:justify-end"
                                >
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        class="h-10 justify-center sm:h-8"
                                        :disabled="!canGoPrev"
                                        @click="prevQuestion(false)"
                                    >
                                        <ArrowLeft />
                                        <span>Prev</span>
                                    </Button>

                                    <div class="flex flex-1 items-center justify-end gap-2 sm:flex-initial">
                                        <template v-if="isBattleEnded">
                                            <Button
                                                v-if="battleState.outcome === 'defeat'"
                                                type="button"
                                                variant="outline"
                                                size="sm"
                                                class="h-10 justify-center sm:h-8"
                                                @click="exitBattleToPractice(false)"
                                            >
                                                Continue in Practice
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                class="h-10 flex-1 justify-center sm:h-8 sm:flex-initial"
                                                @click="finishQuiz(true)"
                                            >
                                                <Trophy v-if="battleState.outcome === 'victory'" />
                                                <Skull v-else />
                                                <span>
                                                    {{
                                                        battleState.outcome === 'victory'
                                                            ? 'Claim Victory & View Results'
                                                            : 'Defeated · View Battle Results'
                                                    }}
                                                </span>
                                                <ArrowRight />
                                            </Button>
                                        </template>

                                        <template v-else-if="examMode">
                                            <Button
                                                v-if="canGoNext"
                                                type="button"
                                                variant="outline"
                                                size="sm"
                                                class="h-10 justify-center sm:h-8"
                                                @click="nextQuestion(false)"
                                            >
                                                <span>Next</span>
                                                <ArrowRight />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                class="h-10 flex-1 justify-center sm:h-8 sm:flex-initial"
                                                @click="requestSubmitExam"
                                            >
                                                <span>Submit Exam</span>
                                                <ArrowRight />
                                            </Button>
                                        </template>

                                        <template v-else-if="!isAnswered">
                                            <Button
                                                v-if="needsExplicitSubmit"
                                                type="button"
                                                size="sm"
                                                class="h-10 flex-1 justify-center sm:h-8 sm:flex-initial"
                                                :disabled="!canSubmitDraft"
                                                @click="submitCurrentDraft"
                                            >
                                                Check Answer
                                            </Button>
                                            <span
                                                v-else-if="!canGoNext"
                                                class="py-1 text-right text-xs font-medium text-muted-foreground sm:hidden"
                                            >
                                                Tap an option to answer
                                            </span>
                                            <Button
                                                v-if="canGoNext"
                                                type="button"
                                                variant="outline"
                                                size="sm"
                                                class="h-10 justify-center sm:h-8"
                                                @click="nextQuestion(false)"
                                            >
                                                <span>Next</span>
                                                <ArrowRight />
                                            </Button>
                                        </template>

                                        <template v-else>
                                            <Button
                                                v-if="canGoNext && allAnswered"
                                                type="button"
                                                variant="outline"
                                                size="sm"
                                                class="h-10 justify-center sm:h-8"
                                                @click="finishQuiz"
                                            >
                                                Results
                                            </Button>
                                            <Button
                                                v-if="canGoNext"
                                                type="button"
                                                size="sm"
                                                class="h-10 flex-1 justify-center sm:h-8 sm:flex-initial"
                                                @click="nextQuestion(false)"
                                            >
                                                <span>Next Question</span>
                                                <ArrowRight />
                                            </Button>
                                            <Button
                                                v-else-if="allAnswered"
                                                type="button"
                                                size="sm"
                                                class="h-10 flex-1 justify-center sm:h-8 sm:flex-initial"
                                                @click="finishQuiz"
                                            >
                                                <span>View Score Breakdown</span>
                                                <ArrowRight />
                                            </Button>
                                            <Button
                                                v-else
                                                type="button"
                                                size="sm"
                                                class="h-10 flex-1 justify-center sm:h-8 sm:flex-initial"
                                                @click="goToFirstUnanswered"
                                            >
                                                <span>Next Unanswered (Q{{ firstUnansweredIndex + 1 }})</span>
                                                <ArrowRight />
                                            </Button>
                                        </template>
                                    </div>
                                </div>
                            </CardFooter>
                        </Card>
                    </div>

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
                                    <CardContent class="flex flex-col gap-3 p-4 pr-5">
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

                                        <template v-if="displayedExplanation && !isFetching && !isStreaming">
                                            <Separator />
                                            <div v-if="currentTutorFollowups.length > 0" class="flex flex-col gap-2.5">
                                                <div
                                                    v-for="(turn, turnIdx) in currentTutorFollowups"
                                                    :key="turnIdx"
                                                    class="rounded-lg px-3 py-2 text-xs"
                                                    :class="
                                                        turn.role === 'user'
                                                            ? 'ml-4 bg-primary text-primary-foreground'
                                                            : 'mr-2 border border-border bg-muted/50 text-foreground'
                                                    "
                                                >
                                                    <p v-if="turn.role === 'user'" class="whitespace-pre-wrap">
                                                        {{ turn.content }}
                                                    </p>
                                                    <p
                                                        v-else-if="!turn.content && tutorFollowupStreaming"
                                                        class="text-muted-foreground"
                                                    >
                                                        {{ tutorThinkingLabel }}
                                                    </p>
                                                    <MarkdownContent v-else :content="turn.content" size="xs" />
                                                </div>
                                            </div>

                                            <p v-if="tutorFollowupError" class="text-xs text-destructive">
                                                {{ tutorFollowupError }}
                                            </p>

                                            <div class="flex flex-wrap gap-1.5">
                                                <button
                                                    v-for="chip in tutorQuickPrompts"
                                                    :key="chip"
                                                    type="button"
                                                    :disabled="tutorFollowupStreaming"
                                                    class="rounded-full border border-border bg-secondary/60 px-2.5 py-1 text-[11px] font-medium text-foreground transition hover:bg-accent disabled:opacity-50"
                                                    @click="sendTutorFollowup(chip)"
                                                >
                                                    {{ chip }}
                                                </button>
                                            </div>
                                        </template>
                                    </CardContent>
                                </ScrollArea>

                                <form
                                    v-if="displayedExplanation && !isFetching && !isStreaming"
                                    class="flex shrink-0 items-center gap-2 border-t border-border bg-card p-3"
                                    @submit.prevent="sendTutorFollowup()"
                                >
                                    <Input
                                        v-model="tutorFollowupInput"
                                        type="text"
                                        maxlength="1000"
                                        :disabled="tutorFollowupStreaming"
                                        placeholder="Ask a follow-up question…"
                                        class="h-8 flex-1 text-xs"
                                    />
                                    <Button
                                        type="submit"
                                        size="icon-sm"
                                        :disabled="!tutorFollowupInput.trim() || tutorFollowupStreaming"
                                        aria-label="Send follow-up question"
                                    >
                                        <Send class="size-3.5" />
                                    </Button>
                                </form>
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
                                <template v-if="battleMode">
                                    <div class="flex flex-col items-center gap-2">
                                        <div class="flex items-center justify-center gap-2">
                                            <Trophy
                                                v-if="battleState.outcome === 'victory'"
                                                class="size-5 text-warning"
                                            />
                                            <Skull v-else class="size-5 text-destructive" />
                                            <p
                                                class="text-xs font-semibold tracking-wider text-muted-foreground uppercase"
                                            >
                                                {{ battleState.outcome === 'victory' ? 'Battle Victory' : 'Defeated' }}
                                            </p>
                                        </div>
                                        <Badge
                                            variant="outline"
                                            class="font-mono text-xs font-semibold"
                                            :class="battleRankBadgeClass(battleRank)"
                                        >
                                            Rank {{ battleRank }}
                                        </Badge>
                                    </div>
                                </template>
                                <p v-else class="text-xs font-semibold tracking-wider text-muted-foreground uppercase">
                                    {{
                                        sessionMode === 'missed'
                                            ? 'Missed Questions Retake'
                                            : examMode
                                              ? timedOut
                                                  ? 'Exam Results · Time Expired'
                                                  : 'Exam Results'
                                              : 'Quiz Results'
                                    }}
                                </p>
                                <p class="mt-1 font-mono text-5xl font-bold tracking-tight text-foreground">
                                    {{ scorePercent }}%
                                </p>
                                <p class="text-xs text-muted-foreground">
                                    {{ correctCount }} of {{ effectiveTotalQuestions }} answered correctly
                                    <span v-if="battleMode && effectiveTotalQuestions < sessionQuestions.length">
                                        ({{ sessionQuestions.length }} in wave)
                                    </span>
                                </p>
                                <p
                                    v-if="sessionMode === 'missed' && wrongCount === 0"
                                    class="mt-1 text-xs font-medium text-success"
                                >
                                    All missed questions mastered!
                                </p>
                            </CardHeader>

                            <CardContent class="flex flex-col gap-4 px-5">
                                <div v-if="battleMode" class="grid grid-cols-2 gap-2">
                                    <div class="rounded-lg border border-border bg-muted/40 p-2.5 text-center">
                                        <p
                                            class="inline-flex items-center justify-center gap-1 text-[11px] font-medium text-muted-foreground"
                                        >
                                            <Swords class="size-3 text-primary" />
                                            Monsters Defeated
                                        </p>
                                        <p class="mt-0.5 font-mono text-lg font-bold text-foreground">
                                            {{ battleState.monstersDefeated }}
                                        </p>
                                    </div>
                                    <div class="rounded-lg border border-border bg-muted/40 p-2.5 text-center">
                                        <p
                                            class="inline-flex items-center justify-center gap-1 text-[11px] font-medium text-muted-foreground"
                                        >
                                            <Heart class="size-3 text-destructive" />
                                            Lives Left
                                        </p>
                                        <p class="mt-0.5 font-mono text-lg font-bold text-foreground">
                                            {{ battleState.lives }} / {{ battleState.maxLives }}
                                        </p>
                                    </div>
                                    <div class="rounded-lg border border-border bg-muted/40 p-2.5 text-center">
                                        <p
                                            class="inline-flex items-center justify-center gap-1 text-[11px] font-medium text-muted-foreground"
                                        >
                                            <Trophy class="size-3 text-warning" />
                                            Best Streak
                                        </p>
                                        <p class="mt-0.5 font-mono text-lg font-bold text-foreground">
                                            {{ battleState.bestStreak }}
                                        </p>
                                    </div>
                                    <div class="rounded-lg border border-border bg-muted/40 p-2.5 text-center">
                                        <p
                                            class="inline-flex items-center justify-center gap-1 text-[11px] font-medium text-muted-foreground"
                                        >
                                            <Zap class="size-3 text-brand-spark" />
                                            Total Damage
                                        </p>
                                        <p class="mt-0.5 font-mono text-lg font-bold text-foreground">
                                            {{ battleState.totalDamageDealt }}
                                        </p>
                                    </div>
                                </div>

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
                                            {{ effectiveTotalQuestions }}
                                        </p>
                                    </div>
                                </div>

                                <p v-if="savingSession" class="text-center text-xs text-muted-foreground">
                                    Saving session log…
                                </p>
                                <Alert v-else-if="sessionSaveError" variant="destructive" class="py-2 text-xs">
                                    <AlertDescription>{{ sessionSaveError }}</AlertDescription>
                                </Alert>

                                <div v-if="battleMode" class="flex flex-col gap-2">
                                    <Button type="button" class="w-full" @click="retakeFullQuiz">
                                        <Swords />
                                        Rematch Battle
                                    </Button>
                                    <Button
                                        v-if="missedQuestions.length > 0"
                                        type="button"
                                        variant="secondary"
                                        class="w-full"
                                        @click="retakeMissedQuestions"
                                    >
                                        <RefreshCw />
                                        Retake Missed Questions ({{ missedQuestions.length }})
                                    </Button>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        class="w-full"
                                        @click="exitBattleToPractice(true)"
                                    >
                                        <RotateCcw />
                                        Switch to Practice Mode
                                    </Button>
                                    <Button as-child variant="outline" class="w-full">
                                        <Link :href="`/decks/${deck.id}`" prefetch>
                                            <ArrowLeft />
                                            Back to Deck
                                        </Link>
                                    </Button>
                                </div>
                                <div v-else class="flex flex-col gap-2">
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
                                        <p class="truncate text-[11px] text-muted-foreground">
                                            {{ tutorHeading }}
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
                                    {{ tutorThinkingLabel }} Analyzing your {{ effectiveTotalQuestions }} answers…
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
                                        All ({{ effectiveTotalQuestions }})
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
                                                <div
                                                    class="flex items-start gap-1.5 text-sm leading-snug font-semibold text-foreground"
                                                >
                                                    <span class="shrink-0">{{ item.number }}.</span>
                                                    <MarkdownContent
                                                        :content="item.question.question"
                                                        size="sm"
                                                        :inline="true"
                                                    />
                                                </div>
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

                                            <div v-if="item.question.rationale" class="pt-0.5 text-muted-foreground">
                                                <MarkdownContent :content="item.question.rationale" size="xs" />
                                            </div>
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

    <!-- Quiz Setup & Exam Mode Dialog -->
    <Dialog :open="setupDialogOpen" @update:open="setupDialogOpen = $event">
        <DialogContent class="sm:max-w-md">
            <DialogHeader>
                <DialogTitle>Quiz &amp; Exam Setup</DialogTitle>
                <DialogDescription>
                    Customize practice vs. timed exam mode, question count, and question types. Starting restarts the
                    current session.
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="applyQuizSetup">
                <div
                    class="flex items-center justify-between gap-4 rounded-lg border border-border bg-muted/30 px-3.5 py-2.5"
                >
                    <div class="min-w-0">
                        <Label for="quiz-exam-mode" class="cursor-pointer text-xs font-semibold">
                            Exam Mode (Deferred Grading)
                        </Label>
                        <p class="text-[11px] text-muted-foreground">
                            Hides instant right/wrong feedback and lets you change answers until final submission.
                        </p>
                    </div>
                    <Switch
                        id="quiz-exam-mode"
                        :model-value="draftExamMode"
                        @update:model-value="setDraftExamMode(Boolean($event))"
                    />
                </div>

                <div class="flex flex-col gap-2.5 rounded-lg border border-border bg-muted/30 px-3.5 py-2.5">
                    <div class="flex items-center justify-between gap-4">
                        <div class="min-w-0">
                            <Label for="quiz-battle-mode" class="cursor-pointer text-xs font-semibold">
                                Monster Battle Mode
                            </Label>
                            <p class="text-[11px] text-muted-foreground">
                                Fight a wave of study monsters with streaks, crits, and hearts. Mutually exclusive with
                                Exam Mode.
                            </p>
                        </div>
                        <Switch
                            id="quiz-battle-mode"
                            :model-value="draftBattleMode"
                            @update:model-value="setDraftBattleMode(Boolean($event))"
                        />
                    </div>
                    <div v-if="draftBattleMode" class="flex flex-col gap-1.5 border-t border-border/70 pt-2.5">
                        <Label class="text-[11px] font-medium text-muted-foreground">Starting Lives</Label>
                        <div class="grid grid-cols-1 gap-1.5 sm:grid-cols-3">
                            <button
                                v-for="option in BATTLE_LIVES_OPTIONS"
                                :key="option.value"
                                type="button"
                                :aria-pressed="draftBattleLives === option.value"
                                class="flex flex-col items-start rounded-md border px-2.5 py-1.5 text-left transition-colors"
                                :class="
                                    draftBattleLives === option.value
                                        ? 'border-primary bg-accent-tint text-foreground'
                                        : 'border-border bg-card text-muted-foreground hover:bg-accent/50 hover:text-foreground'
                                "
                                @click="draftBattleLives = option.value"
                            >
                                <span class="text-[11px] leading-tight font-semibold">{{ option.label }}</span>
                                <span class="mt-0.5 text-[10px] leading-tight text-muted-foreground">
                                    {{ option.description }}
                                </span>
                            </button>
                        </div>
                    </div>
                </div>

                <div
                    class="flex items-center justify-between gap-4 rounded-lg border border-border bg-muted/30 px-3.5 py-2.5"
                >
                    <div class="min-w-0">
                        <Label for="quiz-starred-only" class="cursor-pointer text-xs font-semibold">
                            Starred Questions Only ({{ starredQuestionIds.size }})
                        </Label>
                        <p class="text-[11px] text-muted-foreground">
                            {{
                                starredQuestionIds.size > 0
                                    ? 'Focus this session on questions you have starred.'
                                    : 'Star questions during practice or on the deck page to filter them here.'
                            }}
                        </p>
                    </div>
                    <Switch
                        id="quiz-starred-only"
                        :model-value="draftStarredOnly"
                        :disabled="starredQuestionIds.size === 0"
                        @update:model-value="draftStarredOnly = Boolean($event)"
                    />
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label>Time Limit</Label>
                    <div class="flex flex-wrap gap-1.5">
                        <Button
                            v-for="mins in [0, 5, 10, 15, 30]"
                            :key="mins"
                            type="button"
                            size="xs"
                            :variant="draftTimeLimitMinutes === mins ? 'default' : 'outline'"
                            @click="draftTimeLimitMinutes = mins"
                        >
                            {{ mins === 0 ? 'No Limit' : `${mins}m` }}
                        </Button>
                    </div>
                    <div class="mt-1 flex items-center gap-2">
                        <Label for="quiz-custom-minutes" class="text-xs text-muted-foreground">Custom (mins):</Label>
                        <Input
                            id="quiz-custom-minutes"
                            v-model.number="draftTimeLimitMinutes"
                            type="number"
                            min="0"
                            max="180"
                            class="h-7 w-24 font-mono text-xs"
                        />
                    </div>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label>Question Limit</Label>
                    <div class="flex flex-wrap gap-1.5">
                        <Button
                            v-for="count in [0, 5, 10, 20, 30]"
                            :key="count"
                            type="button"
                            size="xs"
                            :variant="draftQuestionCountLimit === count ? 'default' : 'outline'"
                            @click="draftQuestionCountLimit = count"
                        >
                            {{ count === 0 ? `All (${props.questions.length})` : count }}
                        </Button>
                    </div>
                </div>

                <div v-if="availableQuestionTypes.length > 1" class="flex flex-col gap-1.5">
                    <Label>Question Types</Label>
                    <div class="flex flex-wrap gap-1.5">
                        <Button
                            v-for="kind in availableQuestionTypes"
                            :key="kind"
                            type="button"
                            size="xs"
                            :variant="draftSelectedTypes.includes(kind) ? 'default' : 'outline'"
                            @click="toggleDraftQuestionType(kind)"
                        >
                            {{ questionTypeLabel(kind) }}
                        </Button>
                    </div>
                </div>

                <DialogFooter>
                    <Button type="button" variant="outline" @click="setupDialogOpen = false">Cancel</Button>
                    <Button type="submit">Start Session</Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <!-- Confirm Early Exam Submission -->
    <AlertDialog :open="submitExamConfirmOpen" @update:open="submitExamConfirmOpen = $event">
        <AlertDialogContent>
            <AlertDialogHeader>
                <AlertDialogTitle>Submit exam with unanswered questions?</AlertDialogTitle>
                <AlertDialogDescription>
                    You still have {{ remainingCount }} unanswered question{{ remainingCount === 1 ? '' : 's' }}.
                    Unanswered questions will be marked incorrect.
                </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
                <AlertDialogCancel>Keep Answering</AlertDialogCancel>
                <Button type="button" @click="finishQuiz(true)">Submit Exam</Button>
            </AlertDialogFooter>
        </AlertDialogContent>
    </AlertDialog>

    <!-- Confirm Starting a Fresh Battle Mid-Session -->
    <AlertDialog :open="battleStartConfirmOpen" @update:open="battleStartConfirmOpen = $event">
        <AlertDialogContent>
            <AlertDialogHeader>
                <AlertDialogTitle>Start a fresh Battle?</AlertDialogTitle>
                <AlertDialogDescription>
                    Starting Monster Battle Mode will reset your current answers and any exam progress so you can begin
                    with full hearts and a fresh monster wave.
                </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
                <AlertDialogCancel>Cancel</AlertDialogCancel>
                <Button type="button" @click="confirmStartFreshBattle">Start Battle</Button>
            </AlertDialogFooter>
        </AlertDialogContent>
    </AlertDialog>
</template>
