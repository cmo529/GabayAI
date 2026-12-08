<script setup lang="ts">
import { Deferred, Head, Link, router, useForm } from '@inertiajs/vue3';
import {
    AlertCircle,
    AlertTriangle,
    ArrowLeft,
    BookOpen,
    ChevronDown,
    Download,
    Eye,
    EyeOff,
    HelpCircle,
    Loader2,
    Pencil,
    RotateCcw,
    Tag,
    Trash2,
    Upload,
} from '@/components/icons';
import { computed, ref, watch } from 'vue';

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
import { Skeleton } from '@/components/ui/skeleton';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { useDeckGenerationMonitor } from '@/composables/useDeckGenerationMonitor';
import { deterministicShuffledIndices, questionTypeLabel, resolveCorrectIndices } from '@/lib/quiz';
import type { Deck, Flashcard, QuizQuestion, QuizSessionLog, TagSummary } from '@/types/gabay';

const props = defineProps<{
    deck: Deck;
    tags: TagSummary[];
    due_count: number;
    flashcards?: Flashcard[];
    quiz_questions?: QuizQuestion[];
    quiz_session_logs?: QuizSessionLog[];
}>();

const availableTags = ref<TagSummary[]>([...props.tags]);

watch(
    () => props.tags,
    (nextTags) => {
        availableTags.value = [...nextTags];
    },
);

function handleTagCreated(tag: TagSummary): void {
    if (!availableTags.value.some((existing) => existing.id === tag.id)) {
        availableTags.value = [...availableTags.value, tag];
    }
    editForm.clearErrors('tag_id', 'tag_name');
}

const activeTab = ref<string>(props.deck.generation_mode === 'quiz_only' ? 'quiz' : 'flashcards');

const generationModeBadge = computed(() => {
    if (props.deck.model_name === 'json-import') return null;
    if (props.deck.generation_mode === 'flashcards_only') return 'Flashcards Only';
    if (props.deck.generation_mode === 'quiz_only') return 'Quiz Only';
    return null;
});

const generationBannerText = computed(() => {
    const target =
        props.deck.generation_mode === 'flashcards_only'
            ? 'flashcards'
            : props.deck.generation_mode === 'quiz_only'
              ? 'quiz questions'
              : 'flashcards & quiz questions';

    return props.deck.ai_provider === 'google_ai_studio'
        ? `Generating ${target} with Google AI Studio (${props.deck.model_name})…`
        : `Generating ${target} locally with ${props.deck.model_name}…`;
});
const revealedQuestionIds = ref<Set<number>>(new Set());
const importDialogOpen = ref(false);
const importInputMode = ref<string>('file');
const isDraggingJson = ref(false);
const editDialogOpen = ref(false);
const deleteDialogOpen = ref(false);
const deletingDeck = ref(false);
const retrying = ref(false);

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

const editForm = useForm<{
    title: string;
    description: string;
    tag_id: number | null;
    tag_name?: string;
}>({
    title: props.deck.title,
    description: props.deck.description ?? '',
    tag_id: props.deck.tag_id ?? null,
});

const importForm = useForm<{
    cards_file: File | null;
    cards_json: string;
}>({
    cards_file: null,
    cards_json: '',
});

const percent = computed(() => {
    if (props.deck.status === 'ready') return 100;
    if (props.deck.total_chunks <= 0) return props.deck.status === 'processing' ? 12 : 5;
    return Math.min(100, Math.round((props.deck.completed_chunks / props.deck.total_chunks) * 100));
});

const allQuizAnswersRevealed = computed(() => {
    const questions = props.quiz_questions ?? [];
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
    editForm.tag_id = props.deck.tag_id ?? null;
    editDialogOpen.value = true;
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
        .transform((data) =>
            importInputMode.value === 'file' ? { cards_file: data.cards_file } : { cards_json: data.cards_json },
        )
        .post(`/decks/${props.deck.id}/cards/import`, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => {
                importForm.reset();
                importDialogOpen.value = false;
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
                href="/dashboard"
                prefetch
                class="inline-flex w-fit items-center gap-1 text-xs font-medium text-muted-foreground hover:text-foreground"
            >
                <ArrowLeft class="size-3.5" />
                All Decks
            </Link>
            <div class="flex flex-wrap items-center gap-2.5">
                <h1 class="text-2xl font-bold tracking-tight text-foreground break-words">{{ deck.title }}</h1>
                <Badge v-if="deck.tag" as-child variant="outline" class="text-[11px]">
                    <Link :href="`/dashboard?tag=${deck.tag.id}`" prefetch>
                        <Tag class="size-3 text-muted-foreground" />
                        {{ deck.tag.name }}
                    </Link>
                </Badge>
                <Badge
                    v-if="deck.model_name !== 'json-import'"
                    :variant="deck.ai_provider === 'google_ai_studio' ? 'tint' : 'info'"
                    class="text-[11px]"
                >
                    {{ deck.ai_provider === 'google_ai_studio' ? 'Google AI Studio' : 'Ollama' }}
                </Badge>
                <Badge v-if="generationModeBadge" variant="secondary" class="text-[11px]">
                    {{ generationModeBadge }}
                </Badge>
                <Badge variant="outline" class="max-w-full truncate font-mono text-[11px]">{{ deck.model_name }}</Badge>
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

            <DropdownMenu>
                <DropdownMenuTrigger as-child>
                    <Button type="button" variant="outline" size="sm">
                        Actions
                        <ChevronDown />
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" class="w-48">
                    <DropdownMenuGroup>
                        <DropdownMenuItem @select="handleImportDialogChange(true)">
                            <Upload />
                            Import JSON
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
                    </DropdownMenuGroup>

                    <DropdownMenuSeparator />

                    <DropdownMenuGroup>
                        <DropdownMenuItem @select="openEditDialog">
                            <Pencil />
                            Edit Deck
                        </DropdownMenuItem>
                        <DropdownMenuItem variant="destructive" @select="deleteDialogOpen = true">
                            <Trash2 />
                            Delete Deck
                        </DropdownMenuItem>
                    </DropdownMenuGroup>
                </DropdownMenuContent>
            </DropdownMenu>
        </div>
    </div>

    <!-- Import Cards & Quiz Questions Dialog -->
    <Dialog :open="importDialogOpen" @update:open="handleImportDialogChange">
        <DialogContent class="sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>Import Cards &amp; Quiz Questions (JSON)</DialogTitle>
                <DialogDescription>
                    Append items from a GabayAI JSON export (<code>cards</code> and/or <code>quiz_questions</code>) or a
                    JSON array.
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submitImport">
                <Tabs :model-value="importInputMode" @update:model-value="handleImportModeChange">
                    <TabsList class="grid w-full grid-cols-2">
                        <TabsTrigger value="file">Upload File</TabsTrigger>
                        <TabsTrigger value="paste">Paste JSON</TabsTrigger>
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
                                        : 'Drag & drop a .json cards file here'
                                }}
                            </p>
                            <p class="mt-1 text-xs text-muted-foreground">Up to 5 MB · UTF-8 JSON</p>
                            <label
                                class="mt-3 inline-flex cursor-pointer items-center rounded-md border border-border bg-card px-3.5 py-1.5 text-xs font-medium text-foreground shadow-2xs transition hover:bg-accent"
                            >
                                Browse JSON File
                                <input
                                    type="file"
                                    accept=".json,application/json"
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

                    <TabsContent value="paste" class="mt-3">
                        <Textarea
                            v-model="importForm.cards_json"
                            rows="8"
                            placeholder='[{"front": "What is a page fault?", "back": "An exception raised when accessing an unmapped virtual page.", "hint": "Triggered by the MMU"}]'
                            class="font-mono text-xs"
                        />
                        <p v-if="importForm.errors.cards_json" class="mt-1.5 text-xs text-destructive">
                            {{ importForm.errors.cards_json }}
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
                        {{ importForm.processing ? 'Importing…' : 'Import JSON' }}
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
                        Tag / Classification <span class="font-normal text-muted-foreground">(optional)</span>
                    </Label>
                    <TagCombobox
                        id="show-edit-deck-tag"
                        v-model="editForm.tag_id"
                        :tags="availableTags"
                        :in-dialog="true"
                        :disabled="editForm.processing"
                        :invalid="Boolean(editForm.errors.tag_id || editForm.errors.tag_name)"
                        @created="handleTagCreated"
                    />
                    <p v-if="editForm.errors.tag_id || editForm.errors.tag_name" class="text-xs text-destructive">
                        {{ editForm.errors.tag_id ?? editForm.errors.tag_name }}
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
                    {{ deck.error_message ?? 'Unknown AI provider or parsing error.' }}
                </AlertDescription>
            </div>
        </div>
        <Button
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
        <TabsList class="grid w-full grid-cols-3 sm:inline-flex sm:w-fit">
            <TabsTrigger value="flashcards" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                Flashcards
                <Badge variant="secondary" class="ml-1 font-mono text-[11px]">
                    {{ flashcards?.length ?? 0 }}
                </Badge>
            </TabsTrigger>
            <TabsTrigger value="quiz" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                <span>Quiz<span class="hidden sm:inline"> Questions</span></span>
                <Badge variant="secondary" class="ml-1 font-mono text-[11px]">
                    {{ quiz_questions?.length ?? 0 }}
                </Badge>
            </TabsTrigger>
            <TabsTrigger value="history" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                <span><span class="hidden sm:inline">Quiz </span>History</span>
                <Badge variant="secondary" class="ml-1 font-mono text-[11px]">
                    {{ quiz_session_logs?.length ?? 0 }}
                </Badge>
            </TabsTrigger>
        </TabsList>

        <!-- Flashcards Grid -->
        <TabsContent value="flashcards" class="mt-4">
            <Deferred data="flashcards">
                <template #fallback>
                    <div class="grid grid-cols-1 gap-3 lg:grid-cols-2">
                        <Skeleton v-for="n in 4" :key="n" class="h-28 rounded-xl" />
                    </div>
                </template>

                <Card v-if="!flashcards?.length" class="py-10 text-center">
                    <CardContent>
                        <p class="text-sm text-muted-foreground">
                            {{
                                deck.generation_mode === 'quiz_only'
                                    ? 'This deck was generated in Quiz Only mode. Switch to Quiz Questions or open Actions → Import JSON to add flashcards.'
                                    : deck.status === 'pending' || deck.status === 'processing'
                                      ? 'Waiting for the first chunk of flashcards…'
                                      : 'No flashcards in this deck yet. Open Actions → Import JSON above to add cards.'
                            }}
                        </p>
                    </CardContent>
                </Card>

                <div v-else class="grid grid-cols-1 gap-3 lg:grid-cols-2">
                    <Card v-for="(card, index) in flashcards" :key="card.id" class="gap-2.5 py-4 shadow-xs">
                        <CardContent class="flex flex-col gap-2 px-4 sm:px-5">
                            <div
                                class="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5 font-mono text-[11px] text-muted-foreground"
                            >
                                <span>Card #{{ index + 1 }} · Chunk {{ card.source_chunk_index + 1 }}</span>
                                <span>EF {{ card.ease_factor.toFixed(2) }} · {{ card.interval_days }}d</span>
                            </div>
                            <p class="font-semibold leading-snug break-words text-foreground">{{ card.front }}</p>
                            <p class="text-sm leading-relaxed break-words text-muted-foreground">{{ card.back }}</p>
                            <p
                                v-if="card.hint"
                                class="mt-0.5 rounded-md border border-border bg-secondary px-2.5 py-1.5 text-xs font-medium break-words text-foreground"
                            >
                                Hint: {{ card.hint }}
                            </p>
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
                    <CardContent>
                        <p class="text-sm text-muted-foreground">
                            {{
                                deck.generation_mode === 'flashcards_only'
                                    ? 'This deck was generated in Flashcards Only mode. Open Actions → Import JSON above to add quiz questions.'
                                    : deck.status === 'pending' || deck.status === 'processing'
                                      ? 'Waiting for the first chunk of quiz questions…'
                                      : 'No quiz questions in this deck yet. Open Actions → Import JSON above to add quiz questions.'
                            }}
                        </p>
                    </CardContent>
                </Card>

                <div v-else class="flex flex-col gap-3">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <p class="text-xs text-muted-foreground">
                            Correct answers stay hidden until you reveal a question or toggle all answers.
                        </p>
                        <Button type="button" variant="outline" size="xs" @click="toggleAllQuizAnswers">
                            <Transition name="icon-swap" mode="out-in">
                                <EyeOff v-if="allQuizAnswersRevealed" key="hide-all" />
                                <Eye v-else key="show-all" />
                            </Transition>
                            {{ allQuizAnswersRevealed ? 'Hide All Answers' : 'Show All Answers' }}
                        </Button>
                    </div>

                    <div class="grid grid-cols-1 gap-3 xl:grid-cols-2">
                        <Card v-for="(q, index) in quiz_questions" :key="q.id" class="gap-3 py-4 shadow-xs">
                            <CardContent class="flex flex-col gap-3 px-4 sm:px-5">
                                <div class="flex flex-wrap items-center justify-between gap-2">
                                    <div class="flex flex-wrap items-center gap-2">
                                        <span class="font-mono text-[11px] text-muted-foreground">
                                            Q{{ index + 1 }} · Chunk {{ q.source_chunk_index + 1 }}
                                        </span>
                                        <Badge variant="secondary" class="text-[10px]">
                                            {{ questionTypeLabel(q.question_type) }}
                                        </Badge>
                                    </div>
                                    <Button type="button" variant="ghost" size="xs" @click="toggleQuestionAnswer(q.id)">
                                        <Transition name="icon-swap" mode="out-in">
                                            <EyeOff v-if="isQuestionRevealed(q.id)" key="hide-q" />
                                            <Eye v-else key="show-q" />
                                        </Transition>
                                        {{ isQuestionRevealed(q.id) ? 'Hide' : 'Reveal' }}
                                    </Button>
                                </div>

                                <p class="text-sm leading-snug font-semibold break-words text-foreground">
                                    {{ q.question }}
                                </p>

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
                                        <p
                                            v-if="q.rationale"
                                            class="mt-1 leading-relaxed break-words text-foreground/90"
                                        >
                                            {{ q.rationale }}
                                        </p>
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
</template>
