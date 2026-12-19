<script setup lang="ts">
import { Deferred, Head, Link, router, useForm } from '@inertiajs/vue3';
import {
    AlertCircle,
    AlertTriangle,
    Archive,
    ArchiveRestore,
    ArrowLeft,
    BookOpen,
    Bookmark,
    Camera,
    ChevronDown,
    Copy,
    Download,
    Eye,
    EyeOff,
    FileSpreadsheet,
    FileText,
    Globe,
    HelpCircle,
    Images,
    Layers,
    Link2,
    Loader2,
    Lock,
    Pencil,
    Plus,
    Printer,
    RotateCcw,
    Search,
    Share2,
    Sparkles,
    Star,
    Tag,
    Trash2,
    Upload,
    User,
    X,
} from '@/components/icons';
import { computed, onUnmounted, ref, watch } from 'vue';

import MarkdownContent from '@/components/MarkdownContent.vue';
import TagCombobox from '@/components/TagCombobox.vue';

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
import { Card, CardContent } from '@/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuGroup,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Progress } from '@/components/ui/progress';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Skeleton } from '@/components/ui/skeleton';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { useDeckGenerationMonitor } from '@/composables/useDeckGenerationMonitor';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { parseTabularCards } from '@/lib/cardTabular';
import { readXsrfToken } from '@/lib/csrf';
import { MAX_PHOTOS_PER_DECK, type OptimizedPhoto, formatBytes, optimizePhotoForUpload } from '@/lib/photoOptimizer';
import {
    deterministicShuffledIndices,
    questionTypeLabel,
    resolveCorrectIndices,
    resolveShortAnswerAccepted,
} from '@/lib/quiz';
import type {
    Deck,
    DeckAbilities,
    DeckAuthor,
    DeckTagBrief,
    Flashcard,
    GenerationDensity,
    GenerationDifficulty,
    GenerationMode,
    MatchingPair,
    QuizQuestion,
    QuizQuestionType,
    QuizSessionLog,
    TagSummary,
} from '@/types/gabay';

const props = defineProps<{
    deck: Deck;
    can: DeckAbilities;
    author: DeckAuthor;
    deck_tags?: DeckTagBrief[];
    starred_flashcard_ids?: number[];
    starred_quiz_question_ids?: number[];
    is_bookmarked?: boolean;
    share_token?: string | null;
    via_share_link?: boolean;
    has_sources?: boolean;
    ai_configured?: boolean;
    tags: TagSummary[];
    due_count: number;
    flashcards?: Flashcard[];
    quiz_questions?: QuizQuestion[];
    quiz_session_logs?: QuizSessionLog[];
}>();

const { notifyApiError, toastSuccess } = useToast();

const availableTags = ref<TagSummary[]>([...props.tags]);

watch(
    () => props.tags,
    (nextTags) => {
        availableTags.value = [...nextTags];
    },
);

const deckTags = computed<DeckTagBrief[]>(() => {
    if (props.deck_tags && props.deck_tags.length > 0) {
        return props.deck_tags;
    }
    if (props.deck.tags && props.deck.tags.length > 0) {
        return props.deck.tags;
    }
    if (props.deck.tag) {
        return [props.deck.tag];
    }
    return [];
});

const starredFlashcardIds = ref<Set<number>>(new Set(props.starred_flashcard_ids ?? []));
const starredQuestionIds = ref<Set<number>>(new Set(props.starred_quiz_question_ids ?? []));
const togglingFlashcardStarId = ref<number | null>(null);
const togglingQuestionStarId = ref<number | null>(null);
const starredOnlyFilter = ref(false);
const bookmarked = ref(Boolean(props.is_bookmarked));
const togglingBookmark = ref(false);

watch(
    () => props.starred_flashcard_ids,
    (next) => {
        starredFlashcardIds.value = new Set(next ?? []);
    },
);
watch(
    () => props.starred_quiz_question_ids,
    (next) => {
        starredQuestionIds.value = new Set(next ?? []);
    },
);
watch(
    () => props.is_bookmarked,
    (next) => {
        bookmarked.value = Boolean(next);
    },
);

function handleTagCreated(tag: TagSummary): void {
    if (!availableTags.value.some((existing) => existing.id === tag.id)) {
        availableTags.value = [...availableTags.value, tag];
    }
    editForm.clearErrors('tag_ids');
}

const activeTab = ref<string>(props.deck.generation_mode === 'quiz_only' ? 'quiz' : 'flashcards');
const inDeckSearch = ref('');

const normalizedInDeckSearch = computed(() => inDeckSearch.value.trim().toLowerCase());
const hasAnyStarred = computed(() => starredFlashcardIds.value.size > 0 || starredQuestionIds.value.size > 0);

const filteredFlashcards = computed(() => {
    let list = props.flashcards ?? [];
    if (starredOnlyFilter.value) {
        list = list.filter((card) => starredFlashcardIds.value.has(card.id));
    }
    const q = normalizedInDeckSearch.value;
    if (!q) return list;
    return list.filter(
        (card) =>
            card.front.toLowerCase().includes(q) ||
            card.back.toLowerCase().includes(q) ||
            (card.hint?.toLowerCase().includes(q) ?? false) ||
            (card.explanation?.toLowerCase().includes(q) ?? false) ||
            (card.source_citation?.toLowerCase().includes(q) ?? false),
    );
});

const filteredQuizQuestions = computed(() => {
    let list = props.quiz_questions ?? [];
    if (starredOnlyFilter.value) {
        list = list.filter((item) => starredQuestionIds.value.has(item.id));
    }
    const q = normalizedInDeckSearch.value;
    if (!q) return list;
    return list.filter(
        (item) =>
            item.question.toLowerCase().includes(q) ||
            item.rationale.toLowerCase().includes(q) ||
            (item.source_citation?.toLowerCase().includes(q) ?? false) ||
            item.options.some((opt) => opt.toLowerCase().includes(q)) ||
            (item.accepted_answers?.some((ans) => ans.toLowerCase().includes(q)) ?? false) ||
            item.matching_pairs.some(
                (pair) => pair.left.toLowerCase().includes(q) || pair.right.toLowerCase().includes(q),
            ),
    );
});

const generationModeBadge = computed(() => {
    if (['json-import', 'csv-import', 'tsv-import'].includes(props.deck.model_name)) return null;
    if (props.deck.generation_mode === 'flashcards_only') return 'Flashcards Only';
    if (props.deck.generation_mode === 'quiz_only') return 'Quiz Only';
    return null;
});

const generationOptionBadges = computed(() => {
    const badges: string[] = [];
    if (props.deck.difficulty && props.deck.difficulty !== 'standard') {
        badges.push(props.deck.difficulty === 'intro' ? 'Intro' : 'Exam Hard');
    }
    if (props.deck.density && props.deck.density !== 'normal') {
        badges.push(props.deck.density === 'light' ? 'Light' : 'Thorough');
    }
    if (props.deck.output_language?.trim()) {
        badges.push(props.deck.output_language.trim());
    }
    return badges;
});

const generationBannerText = computed(() => {
    const target =
        props.deck.generation_mode === 'flashcards_only'
            ? 'flashcards'
            : props.deck.generation_mode === 'quiz_only'
              ? 'quiz questions'
              : 'flashcards & quiz questions';

    return `Generating ${target}…`;
});
const revealedQuestionIds = ref<Set<number>>(new Set());
const importDialogOpen = ref(false);
const importInputMode = ref<string>('file');
const isDraggingJson = ref(false);
const editDialogOpen = ref(false);
const deleteDialogOpen = ref(false);
const deletingDeck = ref(false);
const retrying = ref(false);
const cloningDeck = ref(false);
const togglingVisibility = ref(false);

let isReconciling = false;

function reconcileDeck(): void {
    if (isReconciling) return;
    isReconciling = true;
    router.reload({
        only: ['deck', 'tags', 'due_count', 'flashcards', 'quiz_questions'],
        preserveErrors: true,
        onFinish: () => {
            isReconciling = false;
        },
    });
}

const { slowDeckIds, elapsedSecondsByDeck, activeNoticeByDeck } = useDeckGenerationMonitor(() => [props.deck], {
    isDetailPage: true,
    onReconcileActive: reconcileDeck,
});

const generationElapsedSeconds = computed(() => elapsedSecondsByDeck.value.get(props.deck.id) ?? 0);
const isGenerationSlow = computed(() => slowDeckIds.value.has(props.deck.id));
const activeDeckNotice = computed(() => activeNoticeByDeck.value.get(props.deck.id) ?? null);

function formatElapsed(seconds: number): string {
    if (seconds < 60) return `${seconds}s`;
    const mins = Math.floor(seconds / 60);
    const secs = seconds % 60;
    return `${mins}m ${secs}s`;
}

const shareDialogOpen = ref(false);
const managingShareLink = ref(false);
const addSourceDialogOpen = ref(false);
const addSourceMode = ref<'paste' | 'upload' | 'photos'>('paste');
const isDraggingSourceFile = ref(false);
const isDraggingSourcePhotos = ref(false);
const sourcePhotos = ref<OptimizedPhoto[]>([]);
const activeSourcePhotoJobs = ref(0);
const optimizingSourcePhotos = computed(() => activeSourcePhotoJobs.value > 0);
const sourcePhotoClientError = ref<string | null>(null);
let sourcePhotoVersion = 0;
const generatingMissingMode = ref(false);

const shareUrl = computed(() => {
    if (!props.share_token) return '';
    if (typeof window !== 'undefined') {
        return `${window.location.origin}/s/${props.share_token}`;
    }
    return `/s/${props.share_token}`;
});

const isDeckBusy = computed(() => props.deck.status === 'pending' || props.deck.status === 'processing');
const canGenerateMore = computed(() => props.can.update && !isDeckBusy.value && Boolean(props.ai_configured));
const canGenerateMissingFlashcards = computed(
    () => canGenerateMore.value && Boolean(props.has_sources) && (props.flashcards?.length ?? 0) === 0,
);
const canGenerateMissingQuiz = computed(
    () => canGenerateMore.value && Boolean(props.has_sources) && (props.quiz_questions?.length ?? 0) === 0,
);

const addSourceForm = useForm<{
    generation_mode: GenerationMode;
    difficulty: GenerationDifficulty;
    density: GenerationDensity;
    output_language: string;
    custom_instructions: string;
    raw_notes: string;
    source_file: File | null;
    photos: File[];
}>({
    generation_mode: props.deck.generation_mode,
    difficulty: props.deck.difficulty ?? 'standard',
    density: props.deck.density ?? 'normal',
    output_language: props.deck.output_language ?? '',
    custom_instructions: props.deck.custom_instructions ?? '',
    raw_notes: '',
    source_file: null,
    photos: [],
});

const editForm = useForm<{
    title: string;
    description: string;
    tag_ids: number[];
    is_public: boolean;
}>({
    title: props.deck.title,
    description: props.deck.description ?? '',
    tag_ids: deckTags.value.map((tag) => tag.id),
    is_public: props.deck.is_public,
});

const importForm = useForm<{
    cards_file: File | null;
    cards_json: string;
    cards_text: string;
    format: 'auto' | 'json' | 'csv' | 'tsv' | 'anki';
}>({
    cards_file: null,
    cards_json: '',
    cards_text: '',
    format: 'auto',
});

const importPreviewNote = computed(() => {
    if (importInputMode.value !== 'paste') return null;
    const raw = importForm.cards_text.trim();
    if (!raw) return null;
    if (
        importForm.format === 'json' ||
        (importForm.format === 'auto' && (raw.startsWith('{') || raw.startsWith('[')))
    ) {
        return 'Detected JSON payload';
    }
    try {
        const parsed = parseTabularCards(raw, importForm.format === 'auto' ? undefined : importForm.format);
        return `Preview: ${parsed.length} flashcard${parsed.length === 1 ? '' : 's'} detected`;
    } catch {
        return null;
    }
});

const percent = computed(() => {
    if (props.deck.status === 'ready') return 100;
    if (props.deck.total_chunks <= 0) return props.deck.status === 'processing' ? 12 : 5;
    return Math.min(100, Math.round((props.deck.completed_chunks / props.deck.total_chunks) * 100));
});

const allQuizAnswersRevealed = computed(() => {
    const questions = filteredQuizQuestions.value;
    return questions.length > 0 && questions.every((q) => revealedQuestionIds.value.has(q.id));
});

interface DeckQuizDisplayMeta {
    correctIndices: number[];
    correctIndexSet: Set<number>;
    shuffledRightIndices: number[];
}

const quizDisplayMeta = computed(() => {
    const map = new Map<number, DeckQuizDisplayMeta>();
    for (const q of props.quiz_questions ?? []) {
        const correctIndices = resolveCorrectIndices(q);
        map.set(q.id, {
            correctIndices,
            correctIndexSet: new Set(correctIndices),
            shuffledRightIndices:
                q.question_type === 'matching' ? deterministicShuffledIndices(q.matching_pairs.length, q.id) : [],
        });
    }
    return map;
});

function isQuestionRevealed(questionId: number): boolean {
    return revealedQuestionIds.value.has(questionId);
}

function toggleQuestionAnswer(questionId: number): void {
    const next = new Set(revealedQuestionIds.value);
    if (next.has(questionId)) {
        next.delete(questionId);
    } else {
        next.add(questionId);
    }
    revealedQuestionIds.value = next;
}

function toggleAllQuizAnswers(): void {
    const questions = props.quiz_questions ?? [];
    if (allQuizAnswersRevealed.value) {
        revealedQuestionIds.value = new Set();
    } else {
        revealedQuestionIds.value = new Set(questions.map((q) => q.id));
    }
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

function scoreBadgeVariant(percentScore: number): 'success' | 'warning' | 'destructive' {
    if (percentScore >= 80) return 'success';
    if (percentScore >= 50) return 'warning';
    return 'destructive';
}

function retryGeneration(): void {
    if (retrying.value) return;
    retrying.value = true;
    router.post(
        `/decks/${props.deck.id}/retries`,
        {},
        {
            preserveScroll: true,
            onFinish: () => {
                retrying.value = false;
            },
        },
    );
}

function openEditDialog(): void {
    editForm.clearErrors();
    editForm.title = props.deck.title;
    editForm.description = props.deck.description ?? '';
    editForm.tag_ids = deckTags.value.map((tag) => tag.id);
    editForm.is_public = props.deck.is_public;
    editDialogOpen.value = true;
}

function toggleArchive(): void {
    if (!props.can.update) return;
    if (props.deck.archived_at) {
        router.delete(`/decks/${props.deck.id}/archive`, { preserveScroll: true });
    } else {
        router.post(`/decks/${props.deck.id}/archive`, {}, { preserveScroll: true });
    }
}

async function toggleBookmark(): Promise<void> {
    if (!props.deck.is_public || togglingBookmark.value) return;
    const wasBookmarked = bookmarked.value;
    bookmarked.value = !wasBookmarked;
    togglingBookmark.value = true;
    try {
        const response = await fetch(`/decks/${props.deck.id}/bookmark`, {
            method: wasBookmarked ? 'DELETE' : 'POST',
            headers: {
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
        });
        if (!response.ok) {
            throw new Error(await extractResponseErrorMessage(response, 'Could not update bookmark.'));
        }
    } catch (err) {
        bookmarked.value = wasBookmarked;
        notifyApiError(parseUnknownErrorMessage(err, 'Could not update bookmark.'), {
            fallbackTitle: 'Bookmark error',
        });
    } finally {
        togglingBookmark.value = false;
    }
}

async function toggleFlashcardStar(cardId: number): Promise<void> {
    if (togglingFlashcardStarId.value === cardId) return;
    const wasStarred = starredFlashcardIds.value.has(cardId);
    const next = new Set(starredFlashcardIds.value);
    if (wasStarred) next.delete(cardId);
    else next.add(cardId);
    starredFlashcardIds.value = next;
    togglingFlashcardStarId.value = cardId;
    try {
        const response = await fetch(`/flashcards/${cardId}/star`, {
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
        const reverted = new Set(starredFlashcardIds.value);
        if (wasStarred) reverted.add(cardId);
        else reverted.delete(cardId);
        starredFlashcardIds.value = reverted;
        notifyApiError(parseUnknownErrorMessage(err, 'Could not update star.'), {
            fallbackTitle: 'Star update failed',
        });
    } finally {
        togglingFlashcardStarId.value = null;
    }
}

async function toggleQuestionStar(questionId: number): Promise<void> {
    if (togglingQuestionStarId.value === questionId) return;
    const wasStarred = starredQuestionIds.value.has(questionId);
    const next = new Set(starredQuestionIds.value);
    if (wasStarred) next.delete(questionId);
    else next.add(questionId);
    starredQuestionIds.value = next;
    togglingQuestionStarId.value = questionId;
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
        togglingQuestionStarId.value = null;
    }
}

function createOrRegenerateShareLink(): void {
    if (managingShareLink.value || !props.can.update) return;
    managingShareLink.value = true;
    router.post(
        `/decks/${props.deck.id}/share-link`,
        {},
        {
            preserveScroll: true,
            onFinish: () => {
                managingShareLink.value = false;
            },
        },
    );
}

function revokeShareLink(): void {
    if (managingShareLink.value || !props.can.update) return;
    managingShareLink.value = true;
    router.delete(`/decks/${props.deck.id}/share-link`, {
        preserveScroll: true,
        onFinish: () => {
            managingShareLink.value = false;
        },
    });
}

async function copyShareUrl(): Promise<void> {
    if (!shareUrl.value || typeof navigator === 'undefined' || !navigator.clipboard) return;
    try {
        await navigator.clipboard.writeText(shareUrl.value);
        toastSuccess('Share link copied to clipboard.');
    } catch {
        notifyApiError('Could not copy link automatically. Please select and copy it manually.', {
            fallbackTitle: 'Clipboard unavailable',
        });
    }
}

function generateMissingMode(mode: 'flashcards_only' | 'quiz_only'): void {
    if (generatingMissingMode.value || !canGenerateMore.value) return;
    generatingMissingMode.value = true;
    router.post(
        `/decks/${props.deck.id}/generations`,
        { mode },
        {
            preserveScroll: true,
            onFinish: () => {
                generatingMissingMode.value = false;
            },
        },
    );
}

function clearSourcePhotos(): void {
    sourcePhotoVersion += 1;
    for (const item of sourcePhotos.value) {
        URL.revokeObjectURL(item.previewUrl);
    }
    sourcePhotos.value = [];
    sourcePhotoClientError.value = null;
}

onUnmounted(() => {
    clearSourcePhotos();
});

function openAddSourceDialog(): void {
    addSourceForm.clearErrors();
    addSourceForm.generation_mode = props.deck.generation_mode;
    addSourceForm.difficulty = props.deck.difficulty ?? 'standard';
    addSourceForm.density = props.deck.density ?? 'normal';
    addSourceForm.output_language = props.deck.output_language ?? '';
    addSourceForm.custom_instructions = props.deck.custom_instructions ?? '';
    addSourceForm.raw_notes = '';
    addSourceForm.source_file = null;
    clearSourcePhotos();
    addSourceMode.value = 'paste';
    addSourceDialogOpen.value = true;
}

function handleAddSourceDialogChange(open: boolean): void {
    if (!open && addSourceForm.processing) return;
    addSourceDialogOpen.value = open;
    if (!open) {
        addSourceForm.clearErrors();
        clearSourcePhotos();
    }
}

function handleAddSourceModeChange(next: string | number): void {
    const mode = String(next) as 'paste' | 'upload' | 'photos';
    addSourceMode.value = mode;
    addSourceForm.clearErrors();
    sourcePhotoClientError.value = null;
}

function handleSourceFileSelect(event: Event): void {
    const target = event.target as HTMLInputElement;
    addSourceForm.source_file = target.files?.[0] ?? null;
    addSourceForm.clearErrors('source_file');
}

function handleSourceFileDrop(event: DragEvent): void {
    isDraggingSourceFile.value = false;
    addSourceForm.source_file = event.dataTransfer?.files?.[0] ?? null;
    addSourceForm.clearErrors('source_file');
}

async function addSourcePhotoFiles(files: File[]): Promise<void> {
    if (files.length === 0) return;
    sourcePhotoClientError.value = null;
    addSourceForm.clearErrors('photos', 'raw_notes');

    const remaining = MAX_PHOTOS_PER_DECK - sourcePhotos.value.length;
    if (remaining <= 0) {
        sourcePhotoClientError.value = `Maximum of ${MAX_PHOTOS_PER_DECK} photos per batch.`;
        return;
    }

    const batch = files.slice(0, remaining);
    const version = sourcePhotoVersion;
    activeSourcePhotoJobs.value += 1;

    try {
        for (const file of batch) {
            const optimized = await optimizePhotoForUpload(file);
            if (version !== sourcePhotoVersion) {
                URL.revokeObjectURL(optimized.previewUrl);
                return;
            }
            sourcePhotos.value = [...sourcePhotos.value, optimized];
        }
    } catch (err) {
        sourcePhotoClientError.value = parseUnknownErrorMessage(err, 'Could not process selected photo.');
    } finally {
        activeSourcePhotoJobs.value = Math.max(0, activeSourcePhotoJobs.value - 1);
    }
}

function handleSourcePhotoSelect(event: Event): void {
    const target = event.target as HTMLInputElement;
    const files = target.files ? Array.from(target.files) : [];
    void addSourcePhotoFiles(files);
    target.value = '';
}

function handleSourcePhotoDrop(event: DragEvent): void {
    isDraggingSourcePhotos.value = false;
    const files = event.dataTransfer?.files ? Array.from(event.dataTransfer.files) : [];
    void addSourcePhotoFiles(files);
}

function removeSourcePhoto(index: number): void {
    const item = sourcePhotos.value[index];
    if (item) {
        URL.revokeObjectURL(item.previewUrl);
    }
    sourcePhotos.value = sourcePhotos.value.filter((_, idx) => idx !== index);
}

function submitAddSource(): void {
    if (addSourceMode.value === 'photos') {
        if (optimizingSourcePhotos.value) return;
        if (sourcePhotos.value.length === 0) {
            sourcePhotoClientError.value = 'Add at least one photo first.';
            return;
        }
        addSourceForm
            .transform((data) => ({
                generation_mode: data.generation_mode,
                difficulty: data.difficulty,
                density: data.density,
                output_language: data.output_language.trim() || null,
                custom_instructions: data.custom_instructions.trim() || null,
                photos: sourcePhotos.value.map((item) => item.file),
            }))
            .post(`/decks/${props.deck.id}/sources`, {
                forceFormData: true,
                queryStringArrayFormat: 'brackets',
                preserveScroll: true,
                onSuccess: () => {
                    addSourceDialogOpen.value = false;
                    clearSourcePhotos();
                },
            });
        return;
    }

    addSourceForm
        .transform((data) => ({
            generation_mode: data.generation_mode,
            difficulty: data.difficulty,
            density: data.density,
            output_language: data.output_language.trim() || null,
            custom_instructions: data.custom_instructions.trim() || null,
            ...(addSourceMode.value === 'upload' ? { source_file: data.source_file } : { raw_notes: data.raw_notes }),
        }))
        .post(`/decks/${props.deck.id}/sources`, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => {
                addSourceDialogOpen.value = false;
                addSourceForm.reset();
            },
        });
}

function toggleVisibility(): void {
    if (togglingVisibility.value || !props.can.update) return;
    togglingVisibility.value = true;
    router.patch(
        `/decks/${props.deck.id}/visibility`,
        { is_public: !props.deck.is_public },
        {
            preserveScroll: true,
            onFinish: () => {
                togglingVisibility.value = false;
            },
        },
    );
}

function cloneDeck(): void {
    if (cloningDeck.value || !props.can.duplicate) return;
    cloningDeck.value = true;
    router.post(
        `/decks/${props.deck.id}/clones`,
        {},
        {
            onFinish: () => {
                cloningDeck.value = false;
            },
        },
    );
}

function handleEditDialogChange(open: boolean): void {
    if (!open && !editForm.processing) {
        editDialogOpen.value = false;
        editForm.clearErrors();
    }
}

function submitEdit(): void {
    editForm.put(`/decks/${props.deck.id}`, {
        preserveScroll: true,
        onSuccess: () => {
            editDialogOpen.value = false;
        },
    });
}

function handleDeleteDialogChange(open: boolean): void {
    if (!open && !deletingDeck.value) {
        deleteDialogOpen.value = false;
    }
}

function confirmDelete(): void {
    if (deletingDeck.value) return;
    deletingDeck.value = true;
    router.delete(`/decks/${props.deck.id}`, {
        onFinish: () => {
            deletingDeck.value = false;
            deleteDialogOpen.value = false;
        },
    });
}

function handleImportDialogChange(open: boolean): void {
    if (!open && importForm.processing) {
        return;
    }
    importDialogOpen.value = open;
    if (!open) {
        importForm.clearErrors();
    }
}

function handleImportModeChange(mode: string | number): void {
    const next = String(mode);
    importInputMode.value = next;
    importForm.clearErrors();
    if (next === 'file') {
        importForm.cards_json = '';
        importForm.cards_text = '';
    } else {
        importForm.cards_file = null;
    }
}

function handleJsonFileSelect(event: Event): void {
    const target = event.target as HTMLInputElement;
    importForm.cards_file = target.files?.[0] ?? null;
    importForm.clearErrors('cards_file');
}

function handleJsonDrop(event: DragEvent): void {
    isDraggingJson.value = false;
    importForm.cards_file = event.dataTransfer?.files?.[0] ?? null;
    importForm.clearErrors('cards_file');
}

function submitImport(): void {
    importForm
        .transform((data) => {
            const fmt = data.format === 'auto' ? {} : { format: data.format };
            if (importInputMode.value === 'file') {
                return { cards_file: data.cards_file, ...fmt };
            }
            const trimmed = data.cards_text.trim();
            if (
                data.format === 'json' ||
                (data.format === 'auto' && (trimmed.startsWith('{') || trimmed.startsWith('[')))
            ) {
                return { cards_json: data.cards_text, ...fmt };
            }
            return { cards_text: data.cards_text, ...fmt };
        })
        .post(`/decks/${props.deck.id}/cards/import`, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => {
                importForm.reset();
                importDialogOpen.value = false;
            },
        });
}

// Inline Flashcard CRUD
const flashcardDialogOpen = ref(false);
const editingFlashcard = ref<Flashcard | null>(null);
const flashcardToDelete = ref<Flashcard | null>(null);
const deletingFlashcard = ref(false);

const flashcardForm = useForm<{
    front: string;
    back: string;
    hint: string;
    explanation: string;
}>({
    front: '',
    back: '',
    hint: '',
    explanation: '',
});

function openCreateFlashcardDialog(): void {
    editingFlashcard.value = null;
    flashcardForm.clearErrors();
    flashcardForm.front = '';
    flashcardForm.back = '';
    flashcardForm.hint = '';
    flashcardForm.explanation = '';
    flashcardDialogOpen.value = true;
}

function openEditFlashcardDialog(card: Flashcard): void {
    editingFlashcard.value = card;
    flashcardForm.clearErrors();
    flashcardForm.front = card.front;
    flashcardForm.back = card.back;
    flashcardForm.hint = card.hint ?? '';
    flashcardForm.explanation = card.explanation ?? '';
    flashcardDialogOpen.value = true;
}

function handleFlashcardDialogChange(open: boolean): void {
    if (!open && !flashcardForm.processing) {
        flashcardDialogOpen.value = false;
        editingFlashcard.value = null;
        flashcardForm.clearErrors();
    }
}

function submitFlashcard(): void {
    const payload = {
        front: flashcardForm.front,
        back: flashcardForm.back,
        hint: flashcardForm.hint.trim() || null,
        explanation: flashcardForm.explanation.trim() || null,
    };

    const action = flashcardForm.transform(() => payload);
    if (editingFlashcard.value) {
        action.put(`/flashcards/${editingFlashcard.value.id}`, {
            preserveScroll: true,
            onSuccess: () => {
                flashcardDialogOpen.value = false;
                editingFlashcard.value = null;
            },
        });
    } else {
        action.post(`/decks/${props.deck.id}/flashcards`, {
            preserveScroll: true,
            onSuccess: () => {
                flashcardDialogOpen.value = false;
            },
        });
    }
}

function confirmDeleteFlashcard(): void {
    if (!flashcardToDelete.value || deletingFlashcard.value) return;
    const id = flashcardToDelete.value.id;
    deletingFlashcard.value = true;
    router.delete(`/flashcards/${id}`, {
        preserveScroll: true,
        onFinish: () => {
            deletingFlashcard.value = false;
            flashcardToDelete.value = null;
        },
    });
}

// Inline Quiz Question CRUD
const questionDialogOpen = ref(false);
const editingQuestion = ref<QuizQuestion | null>(null);
const questionToDelete = ref<QuizQuestion | null>(null);
const deletingQuestion = ref(false);

const questionForm = useForm<{
    question_type: QuizQuestionType;
    question: string;
    options: string[];
    correct_index: number;
    correct_indices: number[];
    matching_pairs: MatchingPair[];
    accepted_answers: string[];
    rationale: string;
}>({
    question_type: 'single_choice',
    question: '',
    options: ['', '', '', ''],
    correct_index: 0,
    correct_indices: [0, 1],
    matching_pairs: [
        { left: '', right: '' },
        { left: '', right: '' },
        { left: '', right: '' },
    ],
    accepted_answers: [''],
    rationale: '',
});

const questionValidationError = computed(() => {
    const errors = questionForm.errors as Record<string, string | undefined>;
    return (
        errors.options ??
        errors.correct_index ??
        errors.correct_indices ??
        errors.matching_pairs ??
        errors.accepted_answers ??
        null
    );
});

function openCreateQuestionDialog(): void {
    editingQuestion.value = null;
    questionForm.clearErrors();
    questionForm.question_type = 'single_choice';
    questionForm.question = '';
    questionForm.options = ['', '', '', ''];
    questionForm.correct_index = 0;
    questionForm.correct_indices = [0, 1];
    questionForm.matching_pairs = [
        { left: '', right: '' },
        { left: '', right: '' },
        { left: '', right: '' },
    ];
    questionForm.accepted_answers = [''];
    questionForm.rationale = '';
    questionDialogOpen.value = true;
}

function openEditQuestionDialog(q: QuizQuestion): void {
    editingQuestion.value = q;
    questionForm.clearErrors();
    questionForm.question_type = q.question_type;
    questionForm.question = q.question;
    questionForm.options =
        q.question_type === 'true_false'
            ? ['True', 'False']
            : q.options.length >= 2
              ? [...q.options]
              : ['', '', '', ''];
    const resolved = resolveCorrectIndices(q);
    questionForm.correct_index = resolved[0] ?? 0;
    questionForm.correct_indices = resolved.length >= 2 ? resolved : [0, 1];
    questionForm.matching_pairs =
        q.matching_pairs.length >= 2
            ? q.matching_pairs.map((pair) => ({ left: pair.left, right: pair.right }))
            : [
                  { left: '', right: '' },
                  { left: '', right: '' },
              ];
    const existingAccepted = resolveShortAnswerAccepted(q);
    questionForm.accepted_answers = existingAccepted.length > 0 ? existingAccepted : [''];
    questionForm.rationale = q.rationale;
    questionDialogOpen.value = true;
}

function handleQuestionDialogChange(open: boolean): void {
    if (!open && !questionForm.processing) {
        questionDialogOpen.value = false;
        editingQuestion.value = null;
        questionForm.clearErrors();
    }
}

function handleQuestionTypeChange(value: unknown): void {
    const nextType = String(value || 'single_choice') as QuizQuestionType;
    questionForm.question_type = nextType;
    questionForm.clearErrors();

    if (nextType === 'true_false') {
        questionForm.options = ['True', 'False'];
        if (questionForm.correct_index > 1) {
            questionForm.correct_index = 0;
        }
    } else if (nextType === 'multiple_select') {
        if (questionForm.options.length < 3) {
            questionForm.options = [...questionForm.options, ...Array(3 - questionForm.options.length).fill('')];
        }
        if (questionForm.correct_indices.length < 2) {
            questionForm.correct_indices = [0, 1];
        }
    } else if (nextType === 'single_choice') {
        if (
            questionForm.options.length < 2 ||
            (questionForm.options[0] === 'True' && questionForm.options[1] === 'False')
        ) {
            questionForm.options = ['', '', '', ''];
            questionForm.correct_index = 0;
        }
    } else if (nextType === 'matching' && questionForm.matching_pairs.length < 2) {
        questionForm.matching_pairs = [
            { left: '', right: '' },
            { left: '', right: '' },
        ];
    } else if (nextType === 'short_answer' && questionForm.accepted_answers.length === 0) {
        questionForm.accepted_answers = [''];
    }
}

function addQuestionOption(): void {
    if (questionForm.options.length < 6) {
        questionForm.options.push('');
    }
}

function removeQuestionOption(index: number): void {
    const min = questionForm.question_type === 'multiple_select' ? 3 : 2;
    if (questionForm.options.length <= min) return;
    questionForm.options.splice(index, 1);
    if (questionForm.correct_index >= questionForm.options.length) {
        questionForm.correct_index = 0;
    }
    questionForm.correct_indices = questionForm.correct_indices
        .filter((idx) => idx !== index)
        .map((idx) => (idx > index ? idx - 1 : idx));
}

function toggleMultipleCorrectIndex(index: number): void {
    const exists = questionForm.correct_indices.includes(index);
    if (exists) {
        questionForm.correct_indices = questionForm.correct_indices.filter((i) => i !== index);
    } else {
        questionForm.correct_indices = [...questionForm.correct_indices, index].sort((a, b) => a - b);
    }
}

function addMatchingPair(): void {
    if (questionForm.matching_pairs.length < 8) {
        questionForm.matching_pairs.push({ left: '', right: '' });
    }
}

function removeMatchingPair(index: number): void {
    if (questionForm.matching_pairs.length <= 2) return;
    questionForm.matching_pairs.splice(index, 1);
}

function addAcceptedAnswer(): void {
    if (questionForm.accepted_answers.length < 10) {
        questionForm.accepted_answers.push('');
    }
}

function removeAcceptedAnswer(index: number): void {
    if (questionForm.accepted_answers.length <= 1) return;
    questionForm.accepted_answers.splice(index, 1);
}

function submitQuestion(): void {
    const type = questionForm.question_type;
    const payload = {
        question_type: type,
        question: questionForm.question,
        options:
            type === 'matching' || type === 'short_answer'
                ? []
                : type === 'true_false'
                  ? ['True', 'False']
                  : questionForm.options,
        correct_index:
            type === 'multiple_select' || type === 'matching' || type === 'short_answer'
                ? null
                : questionForm.correct_index,
        correct_indices:
            type === 'multiple_select'
                ? questionForm.correct_indices
                : type === 'matching' || type === 'short_answer'
                  ? []
                  : [questionForm.correct_index],
        matching_pairs: type === 'matching' ? questionForm.matching_pairs : [],
        accepted_answers:
            type === 'short_answer'
                ? questionForm.accepted_answers.map((a) => a.trim()).filter((a) => a.length > 0)
                : [],
        rationale: questionForm.rationale,
    };

    const action = questionForm.transform(() => payload);
    if (editingQuestion.value) {
        action.put(`/quiz-questions/${editingQuestion.value.id}`, {
            preserveScroll: true,
            onSuccess: () => {
                questionDialogOpen.value = false;
                editingQuestion.value = null;
            },
        });
    } else {
        action.post(`/decks/${props.deck.id}/quiz-questions`, {
            preserveScroll: true,
            onSuccess: () => {
                questionDialogOpen.value = false;
            },
        });
    }
}

function confirmDeleteQuestion(): void {
    if (!questionToDelete.value || deletingQuestion.value) return;
    const id = questionToDelete.value.id;
    deletingQuestion.value = true;
    router.delete(`/quiz-questions/${id}`, {
        preserveScroll: true,
        onFinish: () => {
            deletingQuestion.value = false;
            questionToDelete.value = null;
        },
    });
}
</script>

<template>
    <Head :title="deck.title" />
    <!-- Compact Header -->
    <div class="flex flex-col justify-between gap-4 sm:flex-row sm:items-start">
        <div class="flex min-w-0 flex-col gap-1">
            <Link
                :href="can.update ? '/dashboard' : '/community'"
                prefetch
                class="inline-flex w-fit items-center gap-1 text-xs font-medium text-muted-foreground hover:text-foreground"
            >
                <ArrowLeft class="size-3.5" />
                {{ can.update ? 'All Decks' : 'Public Library' }}
            </Link>
            <div class="flex flex-wrap items-center gap-2.5">
                <h1 class="text-2xl font-bold tracking-tight text-foreground break-words">{{ deck.title }}</h1>
                <Badge v-if="deck.archived_at" variant="secondary" class="text-[11px]">
                    <Archive class="size-3 text-muted-foreground" />
                    Archived
                </Badge>
                <Badge :variant="deck.is_public ? 'info' : 'outline'" class="text-[11px]">
                    <Globe v-if="deck.is_public" class="size-3" />
                    <Lock v-else class="size-3 text-muted-foreground" />
                    {{ deck.is_public ? 'Public' : 'Private' }}
                </Badge>
                <Badge v-if="props.via_share_link" variant="warning" class="text-[11px]">
                    <Link2 class="size-3" />
                    Shared via link
                </Badge>
                <Badge v-if="!can.update" variant="secondary" class="text-[11px]">
                    <User class="size-3 text-muted-foreground" />
                    by {{ author.name }}
                </Badge>
                <template v-if="deckTags.length > 0">
                    <Badge v-for="tag in deckTags" :key="tag.id" as-child variant="outline" class="text-[11px]">
                        <Link
                            :href="
                                can.update
                                    ? `/dashboard?tag=${tag.id}`
                                    : `/community?tag=${encodeURIComponent(tag.name)}`
                            "
                            prefetch
                        >
                            <Tag class="size-3 text-muted-foreground" />
                            {{ tag.name }}
                        </Link>
                    </Badge>
                </template>
                <Badge v-if="generationModeBadge" variant="secondary" class="text-[11px]">
                    {{ generationModeBadge }}
                </Badge>
                <Badge v-for="optBadge in generationOptionBadges" :key="optBadge" variant="outline" class="text-[11px]">
                    {{ optBadge }}
                </Badge>
            </div>
            <p v-if="deck.description" class="text-sm text-muted-foreground">{{ deck.description }}</p>
        </div>

        <div class="flex shrink-0 flex-wrap items-center gap-2">
            <Button v-if="(flashcards?.length ?? 0) > 0" as-child size="sm">
                <Link :href="due_count > 0 ? `/decks/${deck.id}/study` : `/decks/${deck.id}/study?all=true`" prefetch>
                    <BookOpen />
                    {{ due_count > 0 ? `Study (${due_count})` : 'Practice All' }}
                </Link>
            </Button>
            <Button v-if="(quiz_questions?.length ?? 0) > 0" as-child size="sm">
                <Link :href="`/decks/${deck.id}/quiz`" prefetch>
                    <HelpCircle />
                    Take Quiz ({{ quiz_questions?.length ?? 0 }})
                </Link>
            </Button>

            <Button
                v-if="deck.is_public"
                type="button"
                variant="outline"
                size="sm"
                :disabled="togglingBookmark"
                @click="toggleBookmark"
            >
                <Bookmark :class="bookmarked ? 'fill-current text-primary' : ''" />
                {{ bookmarked ? 'Saved' : 'Save' }}
            </Button>

            <Button
                v-if="!can.update && can.duplicate"
                type="button"
                variant="outline"
                size="sm"
                :disabled="cloningDeck"
                @click="cloneDeck"
            >
                <Loader2 v-if="cloningDeck" class="animate-spin" />
                <Copy v-else />
                {{ cloningDeck ? 'Copying…' : 'Copy to My Decks' }}
            </Button>

            <DropdownMenu>
                <DropdownMenuTrigger as-child>
                    <Button type="button" variant="outline" size="sm">
                        Actions
                        <ChevronDown />
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" class="w-48">
                    <DropdownMenuGroup>
                        <DropdownMenuItem v-if="(flashcards?.length ?? 0) > 0" as-child>
                            <Link :href="`/decks/${deck.id}/study?mode=hard`" prefetch>
                                <RotateCcw />
                                Study Hard / Lapsed
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="starredFlashcardIds.size > 0" as-child>
                            <Link :href="`/decks/${deck.id}/study?mode=starred`" prefetch>
                                <Star class="text-warning" />
                                Study Starred ({{ starredFlashcardIds.size }})
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="starredQuestionIds.size > 0" as-child>
                            <Link :href="`/decks/${deck.id}/quiz?mode=starred`" prefetch>
                                <Star class="text-warning" />
                                Quiz Starred ({{ starredQuestionIds.size }})
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="can.update && !isDeckBusy" @select="openAddSourceDialog">
                            <Plus />
                            Add Study Material
                        </DropdownMenuItem>
                        <DropdownMenuItem
                            v-if="canGenerateMissingFlashcards"
                            @select="generateMissingMode('flashcards_only')"
                        >
                            <Sparkles />
                            Generate Flashcards
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="canGenerateMissingQuiz" @select="generateMissingMode('quiz_only')">
                            <Sparkles />
                            Generate Quiz Questions
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="can.update" @select="handleImportDialogChange(true)">
                            <Upload />
                            Import Cards (JSON / CSV / Anki)
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="can.update" @select="shareDialogOpen = true">
                            <Share2 />
                            Share Link
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="!can.update && can.duplicate" @select="cloneDeck">
                            <Copy />
                            Copy to My Decks
                        </DropdownMenuItem>
                        <DropdownMenuItem
                            v-if="(flashcards?.length ?? 0) > 0 || (quiz_questions?.length ?? 0) > 0"
                            as-child
                        >
                            <Link :href="`/decks/${deck.id}/print`">
                                <Printer />
                                Print / Save PDF
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem
                            v-if="(flashcards?.length ?? 0) > 0 || (quiz_questions?.length ?? 0) > 0"
                            as-child
                        >
                            <a :href="`/decks/${deck.id}/cards/export`" download>
                                <Download />
                                Export JSON
                            </a>
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="(flashcards?.length ?? 0) > 0" as-child>
                            <a :href="`/decks/${deck.id}/cards/export?format=csv`" download>
                                <FileSpreadsheet />
                                Export CSV
                            </a>
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="(flashcards?.length ?? 0) > 0" as-child>
                            <a :href="`/decks/${deck.id}/cards/export?format=anki`" download>
                                <FileSpreadsheet />
                                Export Anki TSV
                            </a>
                        </DropdownMenuItem>
                    </DropdownMenuGroup>

                    <template v-if="can.update || can.delete">
                        <DropdownMenuSeparator />

                        <DropdownMenuGroup>
                            <DropdownMenuItem
                                v-if="can.update"
                                :disabled="togglingVisibility"
                                @select="toggleVisibility"
                            >
                                <Lock v-if="deck.is_public" />
                                <Globe v-else />
                                {{ deck.is_public ? 'Make Private' : 'Make Public' }}
                            </DropdownMenuItem>
                            <DropdownMenuItem v-if="can.update" @select="openEditDialog">
                                <Pencil />
                                Edit Deck
                            </DropdownMenuItem>
                            <DropdownMenuItem v-if="can.update" @select="toggleArchive">
                                <ArchiveRestore v-if="deck.archived_at" />
                                <Archive v-else />
                                {{ deck.archived_at ? 'Restore Deck' : 'Archive Deck' }}
                            </DropdownMenuItem>
                            <DropdownMenuItem v-if="can.delete" variant="destructive" @select="deleteDialogOpen = true">
                                <Trash2 />
                                Delete Deck
                            </DropdownMenuItem>
                        </DropdownMenuGroup>
                    </template>
                </DropdownMenuContent>
            </DropdownMenu>
        </div>
    </div>

    <!-- Import Cards & Quiz Questions Dialog -->
    <Dialog :open="importDialogOpen" @update:open="handleImportDialogChange">
        <DialogContent class="sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>Import Cards &amp; Quiz Questions</DialogTitle>
                <DialogDescription>
                    Append flashcards or quiz questions from GabayAI JSON, CSV, TSV, or Anki tab-separated exports.
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submitImport">
                <Tabs :model-value="importInputMode" @update:model-value="handleImportModeChange">
                    <TabsList class="grid w-full grid-cols-2">
                        <TabsTrigger value="file">Upload File</TabsTrigger>
                        <TabsTrigger value="paste">Paste Text / JSON</TabsTrigger>
                    </TabsList>

                    <TabsContent value="file" class="mt-3">
                        <div
                            class="la-trigger flex flex-col items-center justify-center rounded-lg border-2 border-dashed p-7 text-center transition-all duration-200"
                            :class="
                                isDraggingJson
                                    ? 'scale-[1.01] border-primary bg-accent-tint/50'
                                    : 'border-border bg-muted/40 hover:border-accent-border'
                            "
                            @dragover.prevent="isDraggingJson = true"
                            @dragleave.prevent="isDraggingJson = false"
                            @drop.prevent="handleJsonDrop"
                        >
                            <Upload :animate="isDraggingJson" class="size-6 text-muted-foreground" />
                            <p class="mt-2 text-sm font-medium text-foreground">
                                {{
                                    importForm.cards_file
                                        ? importForm.cards_file.name
                                        : 'Drag & drop a .json, .csv, .tsv, or Anki .txt file here'
                                }}
                            </p>
                            <p class="mt-1 text-xs text-muted-foreground">Up to 5 MB · UTF-8 JSON, CSV, or Anki TSV</p>
                            <label
                                class="mt-3 inline-flex cursor-pointer items-center rounded-md border border-border bg-card px-3.5 py-1.5 text-xs font-medium text-foreground shadow-2xs transition hover:bg-accent"
                            >
                                Browse File
                                <input
                                    type="file"
                                    accept=".json,.csv,.tsv,.txt,application/json,text/csv,text/tab-separated-values"
                                    class="sr-only"
                                    @change="handleJsonFileSelect"
                                />
                            </label>
                        </div>
                        <p
                            v-if="importForm.errors.cards_file || importForm.errors.cards_json"
                            class="mt-1.5 text-xs text-destructive"
                        >
                            {{ importForm.errors.cards_file ?? importForm.errors.cards_json }}
                        </p>
                    </TabsContent>

                    <TabsContent value="paste" class="mt-3 flex flex-col gap-2">
                        <Textarea
                            v-model="importForm.cards_text"
                            rows="8"
                            placeholder="Paste JSON, CSV (front,back,hint), or Anki tab-separated lines (front&#9;back&#9;tags)…"
                            class="font-mono text-xs"
                        />
                        <p v-if="importPreviewNote" class="text-[11px] text-muted-foreground">
                            {{ importPreviewNote }}
                        </p>
                        <p
                            v-if="
                                (importForm.errors as Record<string, string | undefined>).cards_text ||
                                importForm.errors.cards_json
                            "
                            class="text-xs text-destructive"
                        >
                            {{
                                (importForm.errors as Record<string, string | undefined>).cards_text ??
                                importForm.errors.cards_json
                            }}
                        </p>
                    </TabsContent>
                </Tabs>

                <DialogFooter>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="importForm.processing"
                        @click="handleImportDialogChange(false)"
                    >
                        Cancel
                    </Button>
                    <Button type="submit" :disabled="importForm.processing">
                        <Loader2 v-if="importForm.processing" class="animate-spin" />
                        {{ importForm.processing ? 'Importing…' : 'Import Cards' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <!-- Edit Deck Dialog -->
    <Dialog :open="editDialogOpen" @update:open="handleEditDialogChange">
        <DialogContent class="sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Edit study deck</DialogTitle>
                <DialogDescription>Update the title, tag, and description for this deck.</DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submitEdit">
                <div class="flex flex-col gap-1.5">
                    <Label for="show-edit-deck-title">Deck Title</Label>
                    <Input
                        id="show-edit-deck-title"
                        v-model="editForm.title"
                        type="text"
                        required
                        maxlength="160"
                        :aria-invalid="Boolean(editForm.errors.title)"
                    />
                    <p v-if="editForm.errors.title" class="text-xs text-destructive">
                        {{ editForm.errors.title }}
                    </p>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label for="show-edit-deck-tag">
                        Tags / Classifications <span class="font-normal text-muted-foreground">(optional)</span>
                    </Label>
                    <TagCombobox
                        id="show-edit-deck-tag"
                        v-model="editForm.tag_ids"
                        :tags="availableTags"
                        :in-dialog="true"
                        :disabled="editForm.processing"
                        :invalid="Boolean(editForm.errors.tag_ids)"
                        @created="handleTagCreated"
                    />
                    <p v-if="editForm.errors.tag_ids" class="text-xs text-destructive">
                        {{ editForm.errors.tag_ids }}
                    </p>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label for="show-edit-deck-description">
                        Description <span class="font-normal text-muted-foreground">(optional)</span>
                    </Label>
                    <Textarea
                        id="show-edit-deck-description"
                        v-model="editForm.description"
                        rows="3"
                        maxlength="1000"
                        :aria-invalid="Boolean(editForm.errors.description)"
                        placeholder="Brief notes about this deck"
                    />
                    <p v-if="editForm.errors.description" class="text-xs text-destructive">
                        {{ editForm.errors.description }}
                    </p>
                </div>

                <div
                    class="flex items-center justify-between gap-4 rounded-lg border border-border bg-muted/25 px-3.5 py-2.5"
                >
                    <div class="flex min-w-0 items-start gap-2.5">
                        <Globe v-if="editForm.is_public" class="mt-0.5 size-4 shrink-0 text-primary" />
                        <Lock v-else class="mt-0.5 size-4 shrink-0 text-muted-foreground" />
                        <div class="min-w-0">
                            <Label for="show-edit-deck-visibility" class="cursor-pointer text-xs font-semibold">
                                {{ editForm.is_public ? 'Public Deck' : 'Private Deck' }}
                            </Label>
                            <p class="text-[11px] text-muted-foreground">
                                {{
                                    editForm.is_public
                                        ? 'Available to all users in the Public Library.'
                                        : 'Only visible to your account.'
                                }}
                            </p>
                        </div>
                    </div>
                    <Switch
                        id="show-edit-deck-visibility"
                        :model-value="editForm.is_public"
                        aria-label="Toggle deck visibility"
                        @update:model-value="editForm.is_public = Boolean($event)"
                    />
                </div>

                <DialogFooter>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="editForm.processing"
                        @click="handleEditDialogChange(false)"
                    >
                        Cancel
                    </Button>
                    <Button type="submit" :disabled="editForm.processing">
                        <Loader2 v-if="editForm.processing" class="animate-spin" />
                        {{ editForm.processing ? 'Saving…' : 'Save Changes' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <!-- Delete Deck Confirmation Dialog -->
    <AlertDialog :open="deleteDialogOpen" @update:open="handleDeleteDialogChange">
        <AlertDialogContent>
            <AlertDialogHeader>
                <AlertDialogTitle>Delete study deck?</AlertDialogTitle>
                <AlertDialogDescription>
                    This will permanently delete
                    <strong class="text-foreground">{{ deck.title }}</strong>
                    along with all of its flashcards, quiz questions, and review history.
                    <span v-if="!can.update && can.delete" class="mt-2 block text-xs text-warning">
                        Admin moderation: this public deck was uploaded by {{ author.name }}.
                    </span>
                </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
                <AlertDialogCancel :disabled="deletingDeck">Cancel</AlertDialogCancel>
                <Button type="button" variant="destructive" :disabled="deletingDeck" @click="confirmDelete">
                    <Loader2 v-if="deletingDeck" class="animate-spin" />
                    {{ deletingDeck ? 'Deleting…' : 'Delete Deck' }}
                </Button>
            </AlertDialogFooter>
        </AlertDialogContent>
    </AlertDialog>

    <!-- Archived Banner -->
    <Alert v-if="deck.archived_at" class="mt-5 flex flex-col justify-between gap-3 sm:flex-row sm:items-center">
        <div class="flex items-start gap-2.5">
            <Archive class="mt-0.5 size-4 shrink-0 text-muted-foreground" />
            <div>
                <AlertTitle>This deck is archived</AlertTitle>
                <AlertDescription>
                    Archived decks are hidden from your active dashboard, due counts, and the Public Library.
                </AlertDescription>
            </div>
        </div>
        <Button v-if="can.update" type="button" variant="outline" size="sm" @click="toggleArchive">
            <ArchiveRestore />
            Restore Deck
        </Button>
    </Alert>

    <!-- Generation Status Banner -->
    <Card v-if="deck.status === 'pending' || deck.status === 'processing'" class="mt-5 gap-3 py-4 shadow-xs">
        <CardContent class="flex flex-col gap-2.5 px-5">
            <div class="flex flex-wrap items-center justify-between gap-2 text-sm font-semibold text-foreground">
                <span class="inline-flex items-center gap-2">
                    <Loader2 class="size-4 animate-spin text-primary" />
                    {{ generationBannerText }}
                </span>
                <span class="font-mono text-xs text-muted-foreground">
                    {{ deck.completed_chunks }} / {{ deck.total_chunks || '…' }} chunks ({{ percent }}%)
                    <template v-if="generationElapsedSeconds >= 15">
                        · {{ formatElapsed(generationElapsedSeconds) }}
                    </template>
                </span>
            </div>
            <Progress :model-value="percent" class="h-2" />
            <Alert v-if="activeDeckNotice" variant="warning" class="px-3.5 py-2.5 text-xs">
                <AlertTriangle class="size-4" />
                <div>
                    <AlertTitle>{{ activeDeckNotice.title }}</AlertTitle>
                    <AlertDescription>{{ activeDeckNotice.message }}</AlertDescription>
                </div>
            </Alert>
            <Alert v-else-if="isGenerationSlow" variant="warning" class="px-3.5 py-2.5 text-xs">
                <AlertTriangle class="size-4" />
                <AlertDescription>
                    {{
                        deck.status === 'pending'
                            ? 'This deck has been queued for a while without starting. Ensure the background queue worker is running, or wait a moment.'
                            : 'Generation is taking longer than usual. High model demand, rate limiting, or dense source material can slow down responses—retrying automatically if needed.'
                    }}
                </AlertDescription>
            </Alert>
            <p class="text-xs text-muted-foreground">
                New cards stream into the list below automatically as each chunk completes. You can safely refresh or
                leave this page.
            </p>
        </CardContent>
    </Card>

    <Alert
        v-else-if="deck.status === 'failed'"
        variant="destructive"
        class="mt-5 flex flex-col justify-between gap-3 sm:flex-row sm:items-center"
    >
        <div class="flex items-start gap-2.5">
            <AlertCircle animate-on-mount class="mt-0.5 size-4 shrink-0" />
            <div>
                <AlertTitle>Deck generation paused with an error</AlertTitle>
                <AlertDescription>
                    {{ deck.error_message ?? 'Generation failed due to an unexpected error.' }}
                </AlertDescription>
            </div>
        </div>
        <Button
            v-if="can.update"
            type="button"
            variant="destructive"
            size="sm"
            class="w-full shrink-0 sm:w-auto"
            :disabled="retrying"
            @click="retryGeneration"
        >
            <Loader2 v-if="retrying" class="animate-spin" />
            <RotateCcw v-else />
            {{ retrying ? 'Retrying…' : 'Retry Generation' }}
        </Button>
    </Alert>

    <!-- Content Tabs -->
    <Tabs v-model="activeTab" class="mt-6">
        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <TabsList class="grid w-full grid-cols-3 sm:inline-flex sm:w-fit">
                <TabsTrigger value="flashcards" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                    Flashcards
                    <Badge variant="secondary" class="ml-1 font-mono text-[11px]">
                        {{
                            normalizedInDeckSearch
                                ? `${filteredFlashcards.length}/${flashcards?.length ?? 0}`
                                : (flashcards?.length ?? 0)
                        }}
                    </Badge>
                </TabsTrigger>
                <TabsTrigger value="quiz" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                    <span>Quiz<span class="hidden sm:inline"> Questions</span></span>
                    <Badge variant="secondary" class="ml-1 font-mono text-[11px]">
                        {{
                            normalizedInDeckSearch
                                ? `${filteredQuizQuestions.length}/${quiz_questions?.length ?? 0}`
                                : (quiz_questions?.length ?? 0)
                        }}
                    </Badge>
                </TabsTrigger>
                <TabsTrigger value="history" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                    <span><span class="hidden sm:inline">Quiz </span>History</span>
                    <Badge variant="secondary" class="ml-1 font-mono text-[11px]">
                        {{ quiz_session_logs?.length ?? 0 }}
                    </Badge>
                </TabsTrigger>
            </TabsList>

            <div
                v-if="(flashcards?.length ?? 0) > 0 || (quiz_questions?.length ?? 0) > 0"
                class="flex flex-wrap items-center gap-2 sm:justify-end"
            >
                <Button
                    v-if="hasAnyStarred || starredOnlyFilter"
                    type="button"
                    size="xs"
                    :variant="starredOnlyFilter ? 'default' : 'outline'"
                    @click="starredOnlyFilter = !starredOnlyFilter"
                >
                    <Star :class="starredOnlyFilter ? 'fill-current' : 'text-warning'" />
                    Starred
                </Button>

                <div class="relative w-full sm:w-56">
                    <Search
                        class="pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2 text-muted-foreground"
                    />
                    <Input
                        v-model="inDeckSearch"
                        type="search"
                        placeholder="Filter cards & questions…"
                        class="h-8 pr-8 pl-8 text-xs"
                        aria-label="Filter deck cards and questions"
                    />
                    <button
                        v-if="inDeckSearch"
                        type="button"
                        aria-label="Clear filter"
                        class="absolute top-1/2 right-2 -translate-y-1/2 rounded p-0.5 text-muted-foreground hover:text-foreground"
                        @click="inDeckSearch = ''"
                    >
                        <X class="size-3.5" />
                    </button>
                </div>
            </div>
        </div>

        <!-- Flashcards Grid -->
        <TabsContent value="flashcards" class="mt-4">
            <Deferred data="flashcards">
                <template #fallback>
                    <div class="grid grid-cols-1 gap-3 lg:grid-cols-2">
                        <Skeleton v-for="n in 4" :key="n" class="h-28 rounded-xl" />
                    </div>
                </template>

                <div v-if="can.update" class="mb-3 flex flex-wrap items-center justify-between gap-2">
                    <p class="text-xs text-muted-foreground">
                        {{
                            normalizedInDeckSearch
                                ? `Showing ${filteredFlashcards.length} of ${flashcards?.length ?? 0} flashcards`
                                : `${flashcards?.length ?? 0} flashcards in this deck`
                        }}
                    </p>
                    <Button type="button" variant="outline" size="xs" @click="openCreateFlashcardDialog">
                        <Plus />
                        Add Flashcard
                    </Button>
                </div>

                <Card v-if="!flashcards?.length" class="py-10 text-center">
                    <CardContent class="flex flex-col items-center gap-3">
                        <p class="text-sm text-muted-foreground">
                            {{
                                deck.generation_mode === 'quiz_only'
                                    ? 'This deck was generated in Quiz Only mode. Switch to Quiz Questions, add a flashcard, or import JSON.'
                                    : deck.status === 'pending' || deck.status === 'processing'
                                      ? 'Waiting for the first chunk of flashcards…'
                                      : 'No flashcards in this deck yet. Add one manually or open Actions → Import JSON.'
                            }}
                        </p>
                        <div class="flex flex-wrap items-center justify-center gap-2">
                            <Button
                                v-if="canGenerateMissingFlashcards"
                                type="button"
                                size="sm"
                                :disabled="generatingMissingMode"
                                @click="generateMissingMode('flashcards_only')"
                            >
                                <Loader2 v-if="generatingMissingMode" class="animate-spin" />
                                <Sparkles v-else />
                                Generate Flashcards from Sources
                            </Button>
                            <Button
                                v-if="can.update && deck.status !== 'pending' && deck.status !== 'processing'"
                                type="button"
                                size="sm"
                                :variant="canGenerateMissingFlashcards ? 'outline' : 'default'"
                                @click="openCreateFlashcardDialog"
                            >
                                <Plus />
                                Add Flashcard
                            </Button>
                        </div>
                    </CardContent>
                </Card>

                <Card v-else-if="filteredFlashcards.length === 0" class="py-8 text-center">
                    <CardContent class="flex flex-col items-center gap-2">
                        <p class="text-sm text-muted-foreground">No flashcards match "{{ inDeckSearch }}".</p>
                        <Button type="button" variant="outline" size="xs" @click="inDeckSearch = ''">
                            Clear Filter
                        </Button>
                    </CardContent>
                </Card>

                <div v-else class="grid grid-cols-1 gap-3 lg:grid-cols-2">
                    <Card v-for="(card, index) in filteredFlashcards" :key="card.id" class="gap-2.5 py-4 shadow-xs">
                        <CardContent class="flex flex-col gap-2 px-4 sm:px-5">
                            <div
                                class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1 font-mono text-[11px] text-muted-foreground"
                            >
                                <div class="flex flex-wrap items-center gap-1.5">
                                    <span>Card #{{ index + 1 }} · Chunk {{ card.source_chunk_index + 1 }}</span>
                                    <Badge
                                        v-if="card.source_citation"
                                        variant="outline"
                                        class="font-sans text-[10px] font-normal"
                                    >
                                        From {{ card.source_citation }}
                                    </Badge>
                                </div>
                                <div class="flex items-center gap-1.5">
                                    <span>EF {{ card.ease_factor.toFixed(2) }} · {{ card.interval_days }}d</span>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon-xs"
                                        :class="
                                            starredFlashcardIds.has(card.id)
                                                ? 'text-warning hover:text-warning/80'
                                                : 'text-muted-foreground hover:text-foreground'
                                        "
                                        :aria-label="
                                            starredFlashcardIds.has(card.id)
                                                ? `Unstar flashcard ${index + 1}`
                                                : `Star flashcard ${index + 1}`
                                        "
                                        :aria-pressed="starredFlashcardIds.has(card.id)"
                                        @click="toggleFlashcardStar(card.id)"
                                    >
                                        <Star :class="starredFlashcardIds.has(card.id) ? 'fill-current' : ''" />
                                    </Button>
                                    <template v-if="can.update">
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon-xs"
                                            :aria-label="`Edit flashcard ${index + 1}`"
                                            @click="openEditFlashcardDialog(card)"
                                        >
                                            <Pencil />
                                        </Button>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon-xs"
                                            class="text-muted-foreground hover:text-destructive"
                                            :aria-label="`Delete flashcard ${index + 1}`"
                                            @click="flashcardToDelete = card"
                                        >
                                            <Trash2 />
                                        </Button>
                                    </template>
                                </div>
                            </div>
                            <MarkdownContent :content="card.front" size="sm" class="font-semibold" />
                            <MarkdownContent :content="card.back" size="sm" class="text-muted-foreground" />
                            <div
                                v-if="card.hint"
                                class="mt-0.5 rounded-md border border-border bg-secondary px-2.5 py-1.5 text-xs font-medium text-foreground"
                            >
                                <span class="font-semibold">Hint: </span>
                                <MarkdownContent :content="card.hint" size="xs" :inline="true" class="inline" />
                            </div>
                            <div
                                v-if="card.explanation"
                                class="rounded-md border border-border/70 bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground"
                            >
                                <MarkdownContent :content="card.explanation" size="xs" />
                            </div>
                        </CardContent>
                    </Card>
                </div>
            </Deferred>
        </TabsContent>

        <!-- Quiz Questions Grid -->
        <TabsContent value="quiz" class="mt-4">
            <Deferred data="quiz_questions">
                <template #fallback>
                    <div class="grid grid-cols-1 gap-3 lg:grid-cols-2">
                        <Skeleton v-for="n in 4" :key="n" class="h-36 rounded-xl" />
                    </div>
                </template>

                <Card v-if="!quiz_questions?.length" class="py-10 text-center">
                    <CardContent class="flex flex-col items-center gap-3">
                        <p class="text-sm text-muted-foreground">
                            {{
                                deck.generation_mode === 'flashcards_only'
                                    ? 'This deck was generated in Flashcards Only mode. Add a quiz question or open Actions → Import JSON.'
                                    : deck.status === 'pending' || deck.status === 'processing'
                                      ? 'Waiting for the first chunk of quiz questions…'
                                      : 'No quiz questions in this deck yet. Add one manually or open Actions → Import JSON.'
                            }}
                        </p>
                        <div class="flex flex-wrap items-center justify-center gap-2">
                            <Button
                                v-if="canGenerateMissingQuiz"
                                type="button"
                                size="sm"
                                :disabled="generatingMissingMode"
                                @click="generateMissingMode('quiz_only')"
                            >
                                <Loader2 v-if="generatingMissingMode" class="animate-spin" />
                                <Sparkles v-else />
                                Generate Quiz from Sources
                            </Button>
                            <Button
                                v-if="can.update && deck.status !== 'pending' && deck.status !== 'processing'"
                                type="button"
                                size="sm"
                                :variant="canGenerateMissingQuiz ? 'outline' : 'default'"
                                @click="openCreateQuestionDialog"
                            >
                                <Plus />
                                Add Question
                            </Button>
                        </div>
                    </CardContent>
                </Card>

                <div v-else class="flex flex-col gap-3">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <p class="text-xs text-muted-foreground">
                            Correct answers stay hidden until you reveal a question or toggle all answers.
                        </p>
                        <div class="flex flex-wrap items-center gap-2">
                            <Button
                                v-if="can.update"
                                type="button"
                                variant="outline"
                                size="xs"
                                @click="openCreateQuestionDialog"
                            >
                                <Plus />
                                Add Question
                            </Button>
                            <Button type="button" variant="outline" size="xs" @click="toggleAllQuizAnswers">
                                <Transition name="icon-swap" mode="out-in">
                                    <EyeOff v-if="allQuizAnswersRevealed" key="hide-all" />
                                    <Eye v-else key="show-all" />
                                </Transition>
                                {{ allQuizAnswersRevealed ? 'Hide All Answers' : 'Show All Answers' }}
                            </Button>
                        </div>
                    </div>

                    <Card v-if="filteredQuizQuestions.length === 0" class="py-8 text-center">
                        <CardContent class="flex flex-col items-center gap-2">
                            <p class="text-sm text-muted-foreground">No quiz questions match "{{ inDeckSearch }}".</p>
                            <Button type="button" variant="outline" size="xs" @click="inDeckSearch = ''">
                                Clear Filter
                            </Button>
                        </CardContent>
                    </Card>

                    <div v-else class="grid grid-cols-1 gap-3 xl:grid-cols-2">
                        <Card v-for="(q, index) in filteredQuizQuestions" :key="q.id" class="gap-3 py-4 shadow-xs">
                            <CardContent class="flex flex-col gap-3 px-4 sm:px-5">
                                <div class="flex flex-wrap items-center justify-between gap-2">
                                    <div class="flex flex-wrap items-center gap-2">
                                        <span class="font-mono text-[11px] text-muted-foreground">
                                            Q{{ index + 1 }} · Chunk {{ q.source_chunk_index + 1 }}
                                        </span>
                                        <Badge variant="secondary" class="text-[10px]">
                                            {{ questionTypeLabel(q.question_type) }}
                                        </Badge>
                                        <Badge
                                            v-if="q.source_citation"
                                            variant="outline"
                                            class="text-[10px] font-normal"
                                        >
                                            From {{ q.source_citation }}
                                        </Badge>
                                    </div>
                                    <div class="flex items-center gap-1">
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon-xs"
                                            :class="
                                                starredQuestionIds.has(q.id)
                                                    ? 'text-warning hover:text-warning/80'
                                                    : 'text-muted-foreground hover:text-foreground'
                                            "
                                            :aria-label="
                                                starredQuestionIds.has(q.id)
                                                    ? `Unstar question ${index + 1}`
                                                    : `Star question ${index + 1}`
                                            "
                                            :aria-pressed="starredQuestionIds.has(q.id)"
                                            @click="toggleQuestionStar(q.id)"
                                        >
                                            <Star :class="starredQuestionIds.has(q.id) ? 'fill-current' : ''" />
                                        </Button>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            @click="toggleQuestionAnswer(q.id)"
                                        >
                                            <Transition name="icon-swap" mode="out-in">
                                                <EyeOff v-if="isQuestionRevealed(q.id)" key="hide-q" />
                                                <Eye v-else key="show-q" />
                                            </Transition>
                                            {{ isQuestionRevealed(q.id) ? 'Hide' : 'Reveal' }}
                                        </Button>
                                        <template v-if="can.update">
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="icon-xs"
                                                :aria-label="`Edit question ${index + 1}`"
                                                @click="openEditQuestionDialog(q)"
                                            >
                                                <Pencil />
                                            </Button>
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="icon-xs"
                                                class="text-muted-foreground hover:text-destructive"
                                                :aria-label="`Delete question ${index + 1}`"
                                                @click="questionToDelete = q"
                                            >
                                                <Trash2 />
                                            </Button>
                                        </template>
                                    </div>
                                </div>

                                <MarkdownContent :content="q.question" size="sm" class="font-semibold" />

                                <div
                                    v-if="q.question_type === 'matching'"
                                    class="grid grid-cols-1 gap-2 sm:grid-cols-2"
                                >
                                    <ul class="flex flex-col gap-1.5">
                                        <li
                                            v-for="(pair, pairIdx) in q.matching_pairs"
                                            :key="`left-${pairIdx}`"
                                            class="rounded-md border border-border bg-muted/40 px-2.5 py-2 text-xs break-words text-foreground"
                                        >
                                            <span class="font-mono font-semibold">{{ pairIdx + 1 }}.</span>
                                            {{ pair.left }}
                                        </li>
                                    </ul>
                                    <ul class="flex flex-col gap-1.5">
                                        <li
                                            v-for="(origIdx, displayIdx) in quizDisplayMeta.get(q.id)
                                                ?.shuffledRightIndices ?? []"
                                            :key="`right-${origIdx}`"
                                            class="rounded-md border border-border bg-muted/40 px-2.5 py-2 text-xs break-words text-muted-foreground"
                                        >
                                            <span class="font-mono font-semibold text-foreground">
                                                {{ String.fromCharCode(65 + displayIdx) }}.
                                            </span>
                                            {{ q.matching_pairs[origIdx]?.right }}
                                        </li>
                                    </ul>
                                </div>

                                <p
                                    v-else-if="q.question_type === 'short_answer'"
                                    class="rounded-md border border-dashed border-border bg-muted/30 px-2.5 py-2 text-xs text-muted-foreground"
                                >
                                    Short answer response · {{ resolveShortAnswerAccepted(q).length }} accepted answer{{
                                        resolveShortAnswerAccepted(q).length === 1 ? '' : 's'
                                    }}
                                </p>

                                <ul v-else class="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                                    <li
                                        v-for="(opt, optIndex) in q.options"
                                        :key="optIndex"
                                        class="flex items-start gap-1.5 rounded-md border px-2.5 py-2 text-xs transition"
                                        :class="
                                            isQuestionRevealed(q.id) &&
                                            quizDisplayMeta.get(q.id)?.correctIndexSet.has(optIndex)
                                                ? 'border-success-border bg-success-subtle font-semibold text-foreground'
                                                : 'border-border bg-muted/40 text-muted-foreground'
                                        "
                                    >
                                        <span class="shrink-0 font-mono font-semibold text-foreground">
                                            {{ String.fromCharCode(65 + optIndex) }}.
                                        </span>
                                        <span class="min-w-0 flex-1 break-words">{{ opt }}</span>
                                    </li>
                                </ul>

                                <Transition name="reveal-fade" mode="out-in">
                                    <button
                                        v-if="!isQuestionRevealed(q.id)"
                                        key="hidden"
                                        type="button"
                                        class="relative w-full overflow-hidden rounded-md border border-dashed border-border bg-muted/40 px-3 py-2 text-left transition hover:border-foreground/60 hover:bg-accent/50"
                                        @click="toggleQuestionAnswer(q.id)"
                                    >
                                        <span
                                            aria-hidden="true"
                                            class="block text-xs text-muted-foreground blur-xs select-none"
                                        >
                                            Correct answer and explanation hidden from view
                                        </span>
                                        <span
                                            class="absolute inset-0 flex items-center justify-center bg-card/65 text-xs font-medium text-foreground backdrop-blur-[2px]"
                                        >
                                            Answer hidden · Click to reveal
                                        </span>
                                    </button>

                                    <div
                                        v-else
                                        key="revealed"
                                        class="rounded-md border border-success-border bg-success-subtle px-3 py-2.5 text-xs text-foreground"
                                    >
                                        <template v-if="q.question_type === 'matching'">
                                            <p class="font-semibold text-success">Correct Matches:</p>
                                            <ul class="mt-1 flex flex-col gap-0.5 text-foreground">
                                                <li
                                                    v-for="(pair, pairIdx) in q.matching_pairs"
                                                    :key="pairIdx"
                                                    class="break-words"
                                                >
                                                    <span class="font-mono font-semibold">{{ pairIdx + 1 }}.</span>
                                                    {{ pair.left }} → <span class="font-medium">{{ pair.right }}</span>
                                                </li>
                                            </ul>
                                        </template>
                                        <p
                                            v-else-if="q.question_type === 'short_answer'"
                                            class="font-semibold break-words text-success"
                                        >
                                            Accepted Answers: {{ resolveShortAnswerAccepted(q).join(' · ') }}
                                        </p>
                                        <p
                                            v-else-if="q.question_type === 'multiple_select'"
                                            class="font-semibold break-words text-success"
                                        >
                                            Correct Answer:
                                            {{
                                                (quizDisplayMeta.get(q.id)?.correctIndices ?? [])
                                                    .map((idx) => String.fromCharCode(65 + idx))
                                                    .join(', ')
                                            }}
                                        </p>
                                        <p v-else class="font-semibold break-words text-success">
                                            Correct Answer:
                                            {{
                                                (quizDisplayMeta.get(q.id)?.correctIndices ?? [])
                                                    .map((idx) => `${String.fromCharCode(65 + idx)}. ${q.options[idx]}`)
                                                    .join(', ')
                                            }}
                                        </p>
                                        <div v-if="q.rationale" class="mt-1.5 text-foreground/90">
                                            <MarkdownContent :content="q.rationale" size="xs" />
                                        </div>
                                    </div>
                                </Transition>
                            </CardContent>
                        </Card>
                    </div>
                </div>
            </Deferred>
        </TabsContent>

        <!-- Quiz History -->
        <TabsContent value="history" class="mt-4">
            <Deferred data="quiz_session_logs">
                <template #fallback>
                    <div class="flex flex-col gap-2">
                        <Skeleton v-for="n in 3" :key="n" class="h-16 rounded-xl" />
                    </div>
                </template>

                <Card v-if="!quiz_session_logs?.length" class="py-10 text-center">
                    <CardContent class="flex flex-col items-center gap-3">
                        <p class="text-sm text-muted-foreground">No quiz sessions logged for this deck yet.</p>
                        <Button v-if="(quiz_questions?.length ?? 0) > 0" as-child size="sm">
                            <Link :href="`/decks/${deck.id}/quiz`" prefetch>
                                <HelpCircle />
                                Start a Quiz Session
                            </Link>
                        </Button>
                    </CardContent>
                </Card>

                <Card v-else class="overflow-hidden py-0 shadow-xs">
                    <ul class="divide-y divide-border">
                        <li
                            v-for="log in quiz_session_logs"
                            :key="log.id"
                            class="flex flex-wrap items-center justify-between gap-3 px-5 py-3.5 text-sm"
                        >
                            <div class="flex flex-col gap-0.5">
                                <p class="font-medium text-foreground">
                                    {{ formatCompletedAt(log.completed_at) }}
                                </p>
                                <p class="text-xs text-muted-foreground">
                                    {{ log.correct_count }} correct · {{ log.wrong_count }} wrong ·
                                    {{ log.total_questions }} questions
                                </p>
                            </div>
                            <Badge :variant="scoreBadgeVariant(log.score_percent)" class="font-mono">
                                {{ log.score_percent }}%
                            </Badge>
                        </li>
                    </ul>
                </Card>
            </Deferred>
        </TabsContent>
    </Tabs>

    <!-- Create / Edit Flashcard Dialog -->
    <Dialog :open="flashcardDialogOpen" @update:open="handleFlashcardDialogChange">
        <DialogContent class="sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>{{ editingFlashcard ? 'Edit flashcard' : 'Add flashcard' }}</DialogTitle>
                <DialogDescription>
                    Supports Markdown and LaTeX math (<code>$x^2$</code> or <code>$$...$$</code>).
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-3.5" @submit.prevent="submitFlashcard">
                <div class="flex flex-col gap-1.5">
                    <Label for="fc-front">Front (Prompt)</Label>
                    <Textarea
                        id="fc-front"
                        v-model="flashcardForm.front"
                        rows="3"
                        required
                        maxlength="2000"
                        placeholder="Question, term, or prompt…"
                        :aria-invalid="Boolean(flashcardForm.errors.front)"
                    />
                    <p v-if="flashcardForm.errors.front" class="text-xs text-destructive">
                        {{ flashcardForm.errors.front }}
                    </p>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label for="fc-back">Back (Answer)</Label>
                    <Textarea
                        id="fc-back"
                        v-model="flashcardForm.back"
                        rows="3"
                        required
                        maxlength="5000"
                        placeholder="Concise, accurate answer…"
                        :aria-invalid="Boolean(flashcardForm.errors.back)"
                    />
                    <p v-if="flashcardForm.errors.back" class="text-xs text-destructive">
                        {{ flashcardForm.errors.back }}
                    </p>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label for="fc-hint">Hint <span class="font-normal text-muted-foreground">(optional)</span></Label>
                    <Input
                        id="fc-hint"
                        v-model="flashcardForm.hint"
                        type="text"
                        maxlength="1000"
                        placeholder="Memory cue without giving away the answer"
                        :aria-invalid="Boolean(flashcardForm.errors.hint)"
                    />
                    <p v-if="flashcardForm.errors.hint" class="text-xs text-destructive">
                        {{ flashcardForm.errors.hint }}
                    </p>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label for="fc-explanation">
                        Explanation <span class="font-normal text-muted-foreground">(optional)</span>
                    </Label>
                    <Textarea
                        id="fc-explanation"
                        v-model="flashcardForm.explanation"
                        rows="2"
                        maxlength="5000"
                        placeholder="Extra context shown after flipping"
                        :aria-invalid="Boolean(flashcardForm.errors.explanation)"
                    />
                    <p v-if="flashcardForm.errors.explanation" class="text-xs text-destructive">
                        {{ flashcardForm.errors.explanation }}
                    </p>
                </div>

                <DialogFooter>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="flashcardForm.processing"
                        @click="handleFlashcardDialogChange(false)"
                    >
                        Cancel
                    </Button>
                    <Button type="submit" :disabled="flashcardForm.processing">
                        <Loader2 v-if="flashcardForm.processing" class="animate-spin" />
                        {{ editingFlashcard ? 'Save Flashcard' : 'Add Flashcard' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <!-- Delete Flashcard Confirmation -->
    <AlertDialog
        :open="flashcardToDelete !== null"
        @update:open="!$event && !deletingFlashcard && (flashcardToDelete = null)"
    >
        <AlertDialogContent>
            <AlertDialogHeader>
                <AlertDialogTitle>Delete this flashcard?</AlertDialogTitle>
                <AlertDialogDescription>
                    This permanently removes the flashcard and its spaced-repetition review logs from this deck.
                </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
                <AlertDialogCancel :disabled="deletingFlashcard">Cancel</AlertDialogCancel>
                <Button
                    type="button"
                    variant="destructive"
                    :disabled="deletingFlashcard"
                    @click="confirmDeleteFlashcard"
                >
                    <Loader2 v-if="deletingFlashcard" class="animate-spin" />
                    {{ deletingFlashcard ? 'Deleting…' : 'Delete Flashcard' }}
                </Button>
            </AlertDialogFooter>
        </AlertDialogContent>
    </AlertDialog>

    <!-- Create / Edit Quiz Question Dialog -->
    <Dialog :open="questionDialogOpen" @update:open="handleQuestionDialogChange">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>{{ editingQuestion ? 'Edit quiz question' : 'Add quiz question' }}</DialogTitle>
                <DialogDescription> Configure the question type, answer choices, and rationale. </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-3.5" @submit.prevent="submitQuestion">
                <div class="flex flex-col gap-1.5">
                    <Label for="qq-type">Question Type</Label>
                    <Select :model-value="questionForm.question_type" @update:model-value="handleQuestionTypeChange">
                        <SelectTrigger id="qq-type" class="w-full">
                            <SelectValue placeholder="Select question type" />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectGroup>
                                <SelectItem value="single_choice">Single Choice</SelectItem>
                                <SelectItem value="multiple_select">Multiple Answer</SelectItem>
                                <SelectItem value="true_false">True / False</SelectItem>
                                <SelectItem value="matching">Matching Pairs</SelectItem>
                                <SelectItem value="short_answer">Short Answer</SelectItem>
                            </SelectGroup>
                        </SelectContent>
                    </Select>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label for="qq-question">Question Stem</Label>
                    <Textarea
                        id="qq-question"
                        v-model="questionForm.question"
                        rows="3"
                        required
                        maxlength="2000"
                        placeholder="Write a clear, self-contained question…"
                        :aria-invalid="Boolean(questionForm.errors.question)"
                    />
                    <p v-if="questionForm.errors.question" class="text-xs text-destructive">
                        {{ questionForm.errors.question }}
                    </p>
                </div>

                <!-- True / False Correct Selector -->
                <div v-if="questionForm.question_type === 'true_false'" class="flex flex-col gap-1.5">
                    <Label>Correct Answer</Label>
                    <div class="grid grid-cols-2 gap-2">
                        <Button
                            type="button"
                            :variant="questionForm.correct_index === 0 ? 'default' : 'outline'"
                            size="sm"
                            @click="questionForm.correct_index = 0"
                        >
                            True
                        </Button>
                        <Button
                            type="button"
                            :variant="questionForm.correct_index === 1 ? 'default' : 'outline'"
                            size="sm"
                            @click="questionForm.correct_index = 1"
                        >
                            False
                        </Button>
                    </div>
                </div>

                <!-- Matching Pairs Editor -->
                <div v-else-if="questionForm.question_type === 'matching'" class="flex flex-col gap-2">
                    <div class="flex items-center justify-between gap-2">
                        <Label>Matching Pairs (2–8)</Label>
                        <Button
                            v-if="questionForm.matching_pairs.length < 8"
                            type="button"
                            variant="outline"
                            size="xs"
                            @click="addMatchingPair"
                        >
                            <Plus />
                            Add Pair
                        </Button>
                    </div>
                    <div
                        v-for="(pair, idx) in questionForm.matching_pairs"
                        :key="idx"
                        class="grid grid-cols-[1fr_1fr_auto] items-center gap-2"
                    >
                        <Input
                            v-model="pair.left"
                            type="text"
                            required
                            maxlength="1000"
                            :placeholder="`Prompt #${idx + 1}`"
                        />
                        <Input
                            v-model="pair.right"
                            type="text"
                            required
                            maxlength="1000"
                            :placeholder="`Match #${idx + 1}`"
                        />
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            :disabled="questionForm.matching_pairs.length <= 2"
                            aria-label="Remove pair"
                            @click="removeMatchingPair(idx)"
                        >
                            <X />
                        </Button>
                    </div>
                </div>

                <!-- Short Answer Accepted Answers Editor -->
                <div v-else-if="questionForm.question_type === 'short_answer'" class="flex flex-col gap-2">
                    <div class="flex items-center justify-between gap-2">
                        <Label>Accepted Answers (1–10)</Label>
                        <Button
                            v-if="questionForm.accepted_answers.length < 10"
                            type="button"
                            variant="outline"
                            size="xs"
                            @click="addAcceptedAnswer"
                        >
                            <Plus />
                            Add Answer
                        </Button>
                    </div>
                    <div
                        v-for="(_ans, idx) in questionForm.accepted_answers"
                        :key="idx"
                        class="flex items-center gap-2"
                    >
                        <Input
                            v-model="questionForm.accepted_answers[idx]"
                            type="text"
                            required
                            maxlength="300"
                            :placeholder="`Accepted answer #${idx + 1}`"
                        />
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            :disabled="questionForm.accepted_answers.length <= 1"
                            aria-label="Remove accepted answer"
                            @click="removeAcceptedAnswer(idx)"
                        >
                            <X />
                        </Button>
                    </div>
                    <p class="text-xs text-muted-foreground">
                        Include abbreviations or phrasing variants. Minor typos are tolerated automatically.
                    </p>
                </div>

                <!-- Single Choice / Multiple Select Options Editor -->
                <div v-else class="flex flex-col gap-2">
                    <div class="flex items-center justify-between gap-2">
                        <Label>
                            Options &amp; Correct
                            {{ questionForm.question_type === 'multiple_select' ? 'Answers (min 2)' : 'Answer' }}
                        </Label>
                        <Button
                            v-if="questionForm.options.length < 6"
                            type="button"
                            variant="outline"
                            size="xs"
                            @click="addQuestionOption"
                        >
                            <Plus />
                            Add Option
                        </Button>
                    </div>

                    <div v-for="(_opt, idx) in questionForm.options" :key="idx" class="flex items-center gap-2">
                        <Button
                            type="button"
                            size="xs"
                            :variant="
                                questionForm.question_type === 'multiple_select'
                                    ? questionForm.correct_indices.includes(idx)
                                        ? 'default'
                                        : 'outline'
                                    : questionForm.correct_index === idx
                                      ? 'default'
                                      : 'outline'
                            "
                            class="w-8 shrink-0 font-mono"
                            :aria-label="`Mark option ${String.fromCharCode(65 + idx)} as correct`"
                            @click="
                                questionForm.question_type === 'multiple_select'
                                    ? toggleMultipleCorrectIndex(idx)
                                    : (questionForm.correct_index = idx)
                            "
                        >
                            {{ String.fromCharCode(65 + idx) }}
                        </Button>
                        <Input
                            v-model="questionForm.options[idx]"
                            type="text"
                            required
                            maxlength="1000"
                            :placeholder="`Option ${String.fromCharCode(65 + idx)}`"
                        />
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            :disabled="
                                questionForm.options.length <=
                                (questionForm.question_type === 'multiple_select' ? 3 : 2)
                            "
                            aria-label="Remove option"
                            @click="removeQuestionOption(idx)"
                        >
                            <X />
                        </Button>
                    </div>
                </div>

                <p v-if="questionValidationError" class="text-xs text-destructive">
                    {{ questionValidationError }}
                </p>

                <div class="flex flex-col gap-1.5">
                    <Label for="qq-rationale">Rationale</Label>
                    <Textarea
                        id="qq-rationale"
                        v-model="questionForm.rationale"
                        rows="2"
                        required
                        maxlength="5000"
                        placeholder="Explain why the correct answer is right…"
                        :aria-invalid="Boolean(questionForm.errors.rationale)"
                    />
                    <p v-if="questionForm.errors.rationale" class="text-xs text-destructive">
                        {{ questionForm.errors.rationale }}
                    </p>
                </div>

                <DialogFooter>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="questionForm.processing"
                        @click="handleQuestionDialogChange(false)"
                    >
                        Cancel
                    </Button>
                    <Button type="submit" :disabled="questionForm.processing">
                        <Loader2 v-if="questionForm.processing" class="animate-spin" />
                        {{ editingQuestion ? 'Save Question' : 'Add Question' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <!-- Delete Quiz Question Confirmation -->
    <AlertDialog
        :open="questionToDelete !== null"
        @update:open="!$event && !deletingQuestion && (questionToDelete = null)"
    >
        <AlertDialogContent>
            <AlertDialogHeader>
                <AlertDialogTitle>Delete this quiz question?</AlertDialogTitle>
                <AlertDialogDescription>
                    This permanently removes the question and any cached AI explanations for it.
                </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
                <AlertDialogCancel :disabled="deletingQuestion">Cancel</AlertDialogCancel>
                <Button type="button" variant="destructive" :disabled="deletingQuestion" @click="confirmDeleteQuestion">
                    <Loader2 v-if="deletingQuestion" class="animate-spin" />
                    {{ deletingQuestion ? 'Deleting…' : 'Delete Question' }}
                </Button>
            </AlertDialogFooter>
        </AlertDialogContent>
    </AlertDialog>

    <!-- Unlisted Share Link Dialog -->
    <Dialog :open="shareDialogOpen" @update:open="shareDialogOpen = $event">
        <DialogContent class="sm:max-w-md">
            <DialogHeader>
                <DialogTitle>Unlisted Share Link</DialogTitle>
                <DialogDescription>
                    Anyone signed in with this link can view, study, quiz, and copy this deck without making it public
                    in the library.
                </DialogDescription>
            </DialogHeader>

            <div class="flex flex-col gap-3">
                <div v-if="props.share_token" class="flex flex-col gap-2">
                    <Label for="share-link-url">Share URL</Label>
                    <div class="flex items-center gap-2">
                        <Input id="share-link-url" :model-value="shareUrl" readonly class="font-mono text-xs" />
                        <Button type="button" variant="outline" size="sm" @click="copyShareUrl">
                            <Copy />
                            Copy
                        </Button>
                    </div>
                    <p class="text-[11px] text-muted-foreground">
                        Regenerating or revoking immediately invalidates the old link for future visitors.
                    </p>
                </div>
                <p v-else class="text-sm text-muted-foreground">
                    No active share link yet. Create one to share this private deck selectively.
                </p>
            </div>

            <DialogFooter class="flex-wrap gap-2">
                <Button
                    v-if="props.share_token"
                    type="button"
                    variant="destructive"
                    size="sm"
                    :disabled="managingShareLink"
                    @click="revokeShareLink"
                >
                    Revoke Link
                </Button>
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    :disabled="managingShareLink"
                    @click="createOrRegenerateShareLink"
                >
                    <Loader2 v-if="managingShareLink" class="animate-spin" />
                    <Link2 v-else />
                    {{ props.share_token ? 'Regenerate Link' : 'Create Share Link' }}
                </Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>

    <!-- Add Study Material Dialog -->
    <Dialog :open="addSourceDialogOpen" @update:open="handleAddSourceDialogChange">
        <DialogContent class="sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>Add Study Material</DialogTitle>
                <DialogDescription>
                    Append more lecture notes, a document, or photos to this deck without removing existing cards.
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submitAddSource">
                <div class="flex flex-col gap-1.5">
                    <Label>What to Generate</Label>
                    <div class="grid grid-cols-3 gap-2">
                        <Button
                            v-for="opt in [
                                { value: 'both', label: 'Both', icon: Layers },
                                { value: 'flashcards_only', label: 'Flashcards', icon: BookOpen },
                                { value: 'quiz_only', label: 'Quiz', icon: HelpCircle },
                            ] as const"
                            :key="opt.value"
                            type="button"
                            size="sm"
                            :variant="addSourceForm.generation_mode === opt.value ? 'default' : 'outline'"
                            @click="addSourceForm.generation_mode = opt.value"
                        >
                            <component :is="opt.icon" />
                            {{ opt.label }}
                        </Button>
                    </div>
                </div>

                <div class="grid grid-cols-1 gap-2.5 rounded-lg border border-border bg-muted/25 p-3 sm:grid-cols-2">
                    <div class="flex flex-col gap-1">
                        <Label class="text-xs">Difficulty</Label>
                        <div class="grid grid-cols-3 gap-1">
                            <Button
                                v-for="opt in [
                                    { value: 'intro', label: 'Intro' },
                                    { value: 'standard', label: 'Standard' },
                                    { value: 'exam_hard', label: 'Exam Hard' },
                                ] as const"
                                :key="opt.value"
                                type="button"
                                size="xs"
                                :variant="addSourceForm.difficulty === opt.value ? 'default' : 'outline'"
                                @click="addSourceForm.difficulty = opt.value"
                            >
                                {{ opt.label }}
                            </Button>
                        </div>
                    </div>

                    <div class="flex flex-col gap-1">
                        <Label class="text-xs">Density</Label>
                        <div class="grid grid-cols-3 gap-1">
                            <Button
                                v-for="opt in [
                                    { value: 'light', label: 'Light' },
                                    { value: 'normal', label: 'Normal' },
                                    { value: 'thorough', label: 'Thorough' },
                                ] as const"
                                :key="opt.value"
                                type="button"
                                size="xs"
                                :variant="addSourceForm.density === opt.value ? 'default' : 'outline'"
                                @click="addSourceForm.density = opt.value"
                            >
                                {{ opt.label }}
                            </Button>
                        </div>
                    </div>

                    <div class="flex flex-col gap-1">
                        <Label for="source-language" class="text-xs">Language</Label>
                        <Input
                            id="source-language"
                            v-model="addSourceForm.output_language"
                            type="text"
                            maxlength="60"
                            placeholder="Auto, English, Filipino, Taglish…"
                            class="h-8 text-xs"
                        />
                    </div>

                    <div class="flex flex-col gap-1">
                        <Label for="source-instructions" class="text-xs">Focus Instructions</Label>
                        <Input
                            id="source-instructions"
                            v-model="addSourceForm.custom_instructions"
                            type="text"
                            maxlength="500"
                            placeholder="Optional focus guidance"
                            class="h-8 text-xs"
                        />
                    </div>
                </div>

                <Tabs :model-value="addSourceMode" @update:model-value="handleAddSourceModeChange">
                    <TabsList class="grid w-full grid-cols-3">
                        <TabsTrigger value="paste">
                            <FileText class="size-3.5" />
                            Paste Notes
                        </TabsTrigger>
                        <TabsTrigger value="upload">
                            <Upload class="size-3.5" />
                            Document
                        </TabsTrigger>
                        <TabsTrigger value="photos">
                            <Camera class="size-3.5" />
                            Photos
                        </TabsTrigger>
                    </TabsList>

                    <TabsContent value="paste" class="mt-3">
                        <Textarea
                            v-model="addSourceForm.raw_notes"
                            rows="7"
                            placeholder="Paste additional notes or readings…"
                        />
                        <p v-if="addSourceForm.errors.raw_notes" class="mt-1.5 text-xs text-destructive">
                            {{ addSourceForm.errors.raw_notes }}
                        </p>
                    </TabsContent>

                    <TabsContent value="upload" class="mt-3">
                        <div
                            class="flex flex-col items-center justify-center rounded-lg border-2 border-dashed p-6 text-center"
                            :class="
                                isDraggingSourceFile ? 'border-primary bg-accent-tint/50' : 'border-border bg-muted/40'
                            "
                            @dragover.prevent="isDraggingSourceFile = true"
                            @dragleave.prevent="isDraggingSourceFile = false"
                            @drop.prevent="handleSourceFileDrop"
                        >
                            <Upload class="size-6 text-muted-foreground" />
                            <p class="mt-2 text-sm font-medium text-foreground">
                                {{
                                    addSourceForm.source_file
                                        ? addSourceForm.source_file.name
                                        : 'Drop a PDF, DOCX, PPT/PPTX, or TXT/MD file'
                                }}
                            </p>
                            <label
                                class="mt-3 inline-flex cursor-pointer items-center rounded-md border border-border bg-card px-3 py-1.5 text-xs font-medium"
                            >
                                Choose File
                                <input
                                    type="file"
                                    accept=".pdf,.txt,.md,.docx,.pptx,.ppt"
                                    class="sr-only"
                                    @change="handleSourceFileSelect"
                                />
                            </label>
                        </div>
                        <p v-if="addSourceForm.errors.source_file" class="mt-1.5 text-xs text-destructive">
                            {{ addSourceForm.errors.source_file }}
                        </p>
                    </TabsContent>

                    <TabsContent value="photos" class="mt-3">
                        <div
                            class="flex flex-col items-center justify-center rounded-lg border-2 border-dashed p-6 text-center"
                            :class="
                                isDraggingSourcePhotos
                                    ? 'border-primary bg-accent-tint/50'
                                    : 'border-border bg-muted/40'
                            "
                            @dragover.prevent="isDraggingSourcePhotos = true"
                            @dragleave.prevent="isDraggingSourcePhotos = false"
                            @drop.prevent="handleSourcePhotoDrop"
                        >
                            <Images class="size-6 text-muted-foreground" />
                            <p class="mt-2 text-xs text-muted-foreground">
                                Add up to {{ MAX_PHOTOS_PER_DECK }} JPEG, PNG, or WebP photos
                            </p>
                            <label
                                class="mt-3 inline-flex cursor-pointer items-center rounded-md border border-border bg-card px-3 py-1.5 text-xs font-medium"
                            >
                                Choose Photos
                                <input
                                    type="file"
                                    accept="image/jpeg,image/png,image/webp"
                                    multiple
                                    class="sr-only"
                                    @change="handleSourcePhotoSelect"
                                />
                            </label>
                        </div>

                        <div v-if="sourcePhotos.length > 0" class="mt-3 grid grid-cols-3 gap-2 sm:grid-cols-4">
                            <div
                                v-for="(item, idx) in sourcePhotos"
                                :key="item.previewUrl"
                                class="relative overflow-hidden rounded-md border border-border"
                            >
                                <img
                                    :src="item.previewUrl"
                                    :alt="`Photo ${idx + 1}`"
                                    class="h-20 w-full object-cover"
                                />
                                <button
                                    type="button"
                                    class="absolute top-1 right-1 rounded-full bg-background/85 p-0.5 text-foreground shadow-xs"
                                    :aria-label="`Remove photo ${idx + 1}`"
                                    @click="removeSourcePhoto(idx)"
                                >
                                    <X class="size-3" />
                                </button>
                                <span class="block truncate px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">
                                    {{ formatBytes(item.optimizedBytes) }}
                                </span>
                            </div>
                        </div>

                        <p
                            v-if="sourcePhotoClientError || addSourceForm.errors.photos"
                            class="mt-1.5 text-xs text-destructive"
                        >
                            {{ sourcePhotoClientError ?? addSourceForm.errors.photos }}
                        </p>
                    </TabsContent>
                </Tabs>

                <DialogFooter>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="addSourceForm.processing"
                        @click="handleAddSourceDialogChange(false)"
                    >
                        Cancel
                    </Button>
                    <Button type="submit" :disabled="addSourceForm.processing || optimizingSourcePhotos">
                        <Loader2 v-if="addSourceForm.processing || optimizingSourcePhotos" class="animate-spin" />
                        {{
                            optimizingSourcePhotos
                                ? 'Optimizing Photos…'
                                : addSourceForm.processing
                                  ? 'Starting…'
                                  : 'Add & Generate'
                        }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
