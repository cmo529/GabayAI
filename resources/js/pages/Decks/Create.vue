<script setup lang="ts">
import { Head, Link, useForm, usePage } from '@inertiajs/vue3';
import {
    AlertCircle,
    ArrowLeft,
    BookOpen,
    Camera,
    ChevronDown,
    ChevronUp,
    FileJson,
    FileText,
    Globe,
    HelpCircle,
    Images,
    Layers,
    Loader2,
    Lock,
    Upload,
    X,
} from '@/components/icons';
import { computed, onUnmounted, ref, watch } from 'vue';

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import TagCombobox from '@/components/TagCombobox.vue';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardFooter } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { MAX_PHOTOS_PER_DECK, type OptimizedPhoto, formatBytes, optimizePhotoForUpload } from '@/lib/photoOptimizer';
import type { AuthUser, GenerationDensity, GenerationDifficulty, GenerationMode, TagSummary } from '@/types/gabay';

const props = defineProps<{
    ai_configured: boolean;
    initial_mode?: 'paste' | 'upload' | 'photos' | 'import';
    tags: TagSummary[];
    initial_tag_id?: number | null;
}>();

const page = usePage<{
    auth?: { user: AuthUser | null };
}>();
const isAdmin = computed(() => page.props.auth?.user?.role === 'admin');

const inputMode = ref<'paste' | 'upload' | 'photos' | 'import'>(props.initial_mode ?? 'paste');
const jsonInputMode = ref<'file' | 'paste'>('file');
const isDragging = ref(false);
const isDraggingPhotos = ref(false);
const isDraggingJson = ref(false);
const photoItems = ref<OptimizedPhoto[]>([]);
const activePhotoJobs = ref(0);
const optimizingPhotos = computed(() => activePhotoJobs.value > 0);
const photoClientError = ref<string | null>(null);
const draggedPhotoIndex = ref<number | null>(null);
let photoSessionVersion = 0;

const form = useForm<{
    title: string;
    description: string;
    tag_ids: number[];
    is_public: boolean;
    generation_mode: GenerationMode;
    difficulty: GenerationDifficulty;
    density: GenerationDensity;
    output_language: string;
    custom_instructions: string;
    raw_notes: string;
    source_file: File | null;
    photos: File[];
    cards_json: string;
    cards_file: File | null;
}>({
    title: '',
    description: '',
    tag_ids: props.initial_tag_id ? [props.initial_tag_id] : [],
    is_public: false,
    generation_mode: 'both',
    difficulty: 'standard',
    density: 'normal',
    output_language: '',
    custom_instructions: '',
    raw_notes: '',
    source_file: null,
    photos: [],
    cards_json: '',
    cards_file: null,
});

const aiConfigurationError = computed(() => (form.errors as Record<string, string | undefined>).ai_provider ?? null);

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
    form.clearErrors('tag_ids');
}

const difficultyOptions: Array<{ value: GenerationDifficulty; label: string; hint: string }> = [
    { value: 'intro', label: 'Intro', hint: 'Foundational definitions & gentle checks' },
    { value: 'standard', label: 'Standard', hint: 'Balanced recall & application' },
    { value: 'exam_hard', label: 'Exam Hard', hint: 'Edge cases, distinctions & synthesis' },
];

const densityOptions: Array<{ value: GenerationDensity; label: string; hint: string }> = [
    { value: 'light', label: 'Light', hint: 'Key takeaways only' },
    { value: 'normal', label: 'Normal', hint: 'Complete core coverage' },
    { value: 'thorough', label: 'Thorough', hint: 'Granular details & examples' },
];

const languagePresets = [
    { value: '', label: 'Auto (Match Source)' },
    { value: 'English', label: 'English' },
    { value: 'Filipino', label: 'Filipino' },
    { value: 'Taglish', label: 'Taglish' },
] as const;

const generationModeOptions: Array<{
    value: GenerationMode;
    label: string;
    description: string;
    icon: typeof Layers;
}> = [
    {
        value: 'both',
        label: 'Both (Deck & Quiz)',
        description: 'Key-concept flashcards + situational & multi-format quiz',
        icon: Layers,
    },
    {
        value: 'flashcards_only',
        label: 'Deck Only (Flashcards)',
        description: 'Active-recall flashcards from key terms and concepts',
        icon: BookOpen,
    },
    {
        value: 'quiz_only',
        label: 'Quiz Only',
        description: 'Situational & applied quiz (MCQ, multi-answer, T/F, matching)',
        icon: HelpCircle,
    },
];

const submitButtonLabel = computed(() => {
    if (optimizingPhotos.value) {
        return 'Optimizing Photos…';
    }
    if (form.processing) {
        return inputMode.value === 'import' ? 'Importing Cards…' : 'Starting Workflow…';
    }
    if (inputMode.value === 'import') {
        return 'Import Deck';
    }
    if (form.generation_mode === 'flashcards_only') {
        return 'Generate Flashcards';
    }
    if (form.generation_mode === 'quiz_only') {
        return 'Generate Quiz';
    }
    return 'Generate Study Deck';
});

const totalOptimizedPhotoBytes = computed(() => photoItems.value.reduce((sum, item) => sum + item.optimizedBytes, 0));
const totalOriginalPhotoBytes = computed(() => photoItems.value.reduce((sum, item) => sum + item.originalBytes, 0));
const photoServerError = computed(() => {
    const errors = form.errors as Record<string, string | undefined>;
    if (errors.photos) {
        return errors.photos;
    }
    const indexedKey = Object.keys(errors).find((key) => key.startsWith('photos.') && Boolean(errors[key]));
    if (indexedKey) {
        return errors[indexedKey];
    }
    return inputMode.value === 'photos' ? errors.raw_notes : undefined;
});

function handleModeChange(value: string | number): void {
    const mode = String(value) as 'paste' | 'upload' | 'photos' | 'import';
    inputMode.value = mode;
    form.clearErrors();
    photoClientError.value = null;
    if (mode !== 'photos') {
        clearPhotos();
    }
    if (mode === 'paste') {
        form.source_file = null;
        form.cards_file = null;
        form.cards_json = '';
    } else if (mode === 'upload') {
        form.raw_notes = '';
        form.cards_file = null;
        form.cards_json = '';
    } else if (mode === 'photos') {
        form.raw_notes = '';
        form.source_file = null;
        form.cards_file = null;
        form.cards_json = '';
    } else {
        form.raw_notes = '';
        form.source_file = null;
    }
}

function isLikelyImageFile(file: File): boolean {
    if (file.type.startsWith('image/')) {
        return true;
    }
    return /\.(jpe?g|png|webp|gif|bmp|heic|heif)$/i.test(file.name);
}

async function addPhotoFiles(fileList: FileList | File[] | null): Promise<void> {
    if (!fileList || fileList.length === 0) {
        return;
    }

    photoClientError.value = null;
    form.clearErrors('photos', 'raw_notes');

    const incoming = Array.from(fileList);
    const validImages = incoming.filter(isLikelyImageFile);
    const skippedNonImages = incoming.length - validImages.length;

    const remainingSlots = MAX_PHOTOS_PER_DECK - photoItems.value.length;
    if (remainingSlots <= 0) {
        photoClientError.value = `You can attach up to ${MAX_PHOTOS_PER_DECK} photos per deck.`;
        return;
    }

    const toProcess = validImages.slice(0, remainingSlots);
    const skippedForLimit = validImages.length - toProcess.length;

    if (toProcess.length === 0) {
        if (skippedNonImages > 0) {
            photoClientError.value = 'Please select image files (JPEG, PNG, or WebP).';
        }
        return;
    }

    const sessionVersion = photoSessionVersion;
    activePhotoJobs.value += 1;
    const errors: string[] = [];

    try {
        for (const file of toProcess) {
            if (sessionVersion !== photoSessionVersion || photoItems.value.length >= MAX_PHOTOS_PER_DECK) {
                break;
            }
            try {
                const optimized = await optimizePhotoForUpload(file);
                if (sessionVersion !== photoSessionVersion || photoItems.value.length >= MAX_PHOTOS_PER_DECK) {
                    URL.revokeObjectURL(optimized.previewUrl);
                    continue;
                }
                photoItems.value.push(optimized);
                if (!form.title.trim()) {
                    const guessed = file.name
                        .replace(/\.[^.]+$/, '')
                        .replace(/[_-]+/g, ' ')
                        .trim();
                    if (guessed) {
                        form.title = guessed;
                    }
                }
            } catch (err) {
                errors.push(err instanceof Error ? err.message : `Could not process "${file.name}".`);
            }
        }
    } finally {
        activePhotoJobs.value = Math.max(0, activePhotoJobs.value - 1);
    }

    if (sessionVersion !== photoSessionVersion) {
        return;
    }

    if (skippedNonImages > 0) {
        errors.push(`Skipped ${skippedNonImages} non-image file${skippedNonImages === 1 ? '' : 's'}.`);
    }
    if (skippedForLimit > 0) {
        errors.push(`Only the first ${MAX_PHOTOS_PER_DECK} photos were added.`);
    }
    if (errors.length > 0) {
        photoClientError.value = errors.join(' ');
    }
}

function handlePhotoInputSelect(event: Event): void {
    const target = event.target as HTMLInputElement;
    void addPhotoFiles(target.files);
    target.value = '';
}

function handlePhotoDrop(event: DragEvent): void {
    isDraggingPhotos.value = false;
    void addPhotoFiles(event.dataTransfer?.files ?? null);
}

function removePhoto(index: number): void {
    const [removed] = photoItems.value.splice(index, 1);
    if (removed) {
        URL.revokeObjectURL(removed.previewUrl);
    }
    photoClientError.value = null;
}

function movePhoto(fromIndex: number, toIndex: number): void {
    if (
        fromIndex === toIndex ||
        fromIndex < 0 ||
        toIndex < 0 ||
        fromIndex >= photoItems.value.length ||
        toIndex >= photoItems.value.length
    ) {
        return;
    }
    const [moved] = photoItems.value.splice(fromIndex, 1);
    if (moved) {
        photoItems.value.splice(toIndex, 0, moved);
    }
}

function handlePhotoDragStart(index: number): void {
    draggedPhotoIndex.value = index;
}

function handlePhotoDragOver(index: number): void {
    if (draggedPhotoIndex.value === null || draggedPhotoIndex.value === index) {
        return;
    }
    movePhoto(draggedPhotoIndex.value, index);
    draggedPhotoIndex.value = index;
}

function handlePhotoDragEnd(): void {
    draggedPhotoIndex.value = null;
}

function clearPhotos(): void {
    photoSessionVersion += 1;
    for (const item of photoItems.value) {
        URL.revokeObjectURL(item.previewUrl);
    }
    photoItems.value = [];
    photoClientError.value = null;
}

onUnmounted(() => {
    clearPhotos();
});

function handleJsonInputModeChange(value: string | number): void {
    const mode = String(value) as 'file' | 'paste';
    jsonInputMode.value = mode;
    form.clearErrors('cards_file', 'cards_json');
    if (mode === 'file') {
        form.cards_json = '';
    } else {
        form.cards_file = null;
    }
}

function handleFileSelect(event: Event): void {
    const target = event.target as HTMLInputElement;
    const file = target.files?.[0] ?? null;
    applyFile(file);
}

function handleDrop(event: DragEvent): void {
    isDragging.value = false;
    const file = event.dataTransfer?.files?.[0] ?? null;
    applyFile(file);
}

function applyFile(file: File | null): void {
    form.source_file = file;
    if (file && !form.title.trim()) {
        form.title = file.name.replace(/\.(pdf|docx|pptx|ppt|txt|md)$/i, '').replace(/[_-]+/g, ' ');
    }
}

function handleJsonFileSelect(event: Event): void {
    const target = event.target as HTMLInputElement;
    const file = target.files?.[0] ?? null;
    applyJsonFile(file);
}

function handleJsonDrop(event: DragEvent): void {
    isDraggingJson.value = false;
    const file = event.dataTransfer?.files?.[0] ?? null;
    applyJsonFile(file);
}

function applyJsonFile(file: File | null): void {
    form.cards_file = file;
    form.clearErrors('cards_file');

    if (!file) {
        return;
    }

    const fallbackTitle = file.name
        .replace(/\.(json|csv|tsv|txt)$/i, '')
        .replace(/-(cards|anki)$/i, '')
        .replace(/[_-]+/g, ' ')
        .trim();

    if (!/\.json$/i.test(file.name)) {
        if (!form.title.trim() && fallbackTitle) {
            form.title = fallbackTitle;
        }
        return;
    }

    file.text()
        .then((text) => {
            if (form.cards_file !== file) {
                return;
            }
            try {
                const parsed = JSON.parse(text.replace(/^\uFEFF/, '')) as {
                    deck?: { title?: unknown; description?: unknown };
                    title?: unknown;
                    description?: unknown;
                };
                const jsonTitle =
                    typeof parsed?.deck?.title === 'string'
                        ? parsed.deck.title
                        : typeof parsed?.title === 'string'
                          ? parsed.title
                          : '';
                const jsonDescription =
                    typeof parsed?.deck?.description === 'string'
                        ? parsed.deck.description
                        : typeof parsed?.description === 'string'
                          ? parsed.description
                          : '';

                if (!form.title.trim()) {
                    form.title = jsonTitle.trim() || fallbackTitle;
                }
                if (!form.description.trim() && jsonDescription.trim()) {
                    form.description = jsonDescription.trim();
                }
            } catch {
                if (!form.title.trim() && fallbackTitle) {
                    form.title = fallbackTitle;
                }
            }
        })
        .catch(() => {
            if (form.cards_file !== file) {
                return;
            }
            if (!form.title.trim() && fallbackTitle) {
                form.title = fallbackTitle;
            }
        });
}

function submit(): void {
    const tagPayload = form.tag_ids.length > 0 ? { tag_ids: form.tag_ids } : {};

    if (inputMode.value === 'import') {
        form.transform((data) => {
            const trimmed = data.cards_json.trim();
            const pastedPayload =
                jsonInputMode.value === 'file'
                    ? { cards_file: data.cards_file }
                    : trimmed.startsWith('{') || trimmed.startsWith('[')
                      ? { cards_json: data.cards_json }
                      : { cards_text: data.cards_json };
            return {
                title: data.title,
                description: data.description,
                is_public: data.is_public,
                ...tagPayload,
                ...pastedPayload,
            };
        }).post('/decks/import', {
            forceFormData: true,
            queryStringArrayFormat: 'brackets',
        });
        return;
    }

    if (inputMode.value === 'photos') {
        if (optimizingPhotos.value) {
            return;
        }
        if (photoItems.value.length === 0) {
            photoClientError.value = 'Add at least one photo before generating a study deck.';
            return;
        }

        form.transform((data) => ({
            title: data.title,
            description: data.description,
            is_public: data.is_public,
            ...tagPayload,
            generation_mode: data.generation_mode,
            difficulty: data.difficulty,
            density: data.density,
            output_language: data.output_language.trim() || null,
            custom_instructions: data.custom_instructions.trim() || null,
            photos: photoItems.value.map((item) => item.file),
        })).post('/decks', {
            forceFormData: true,
            queryStringArrayFormat: 'brackets',
        });
        return;
    }

    form.transform((data) => ({
        title: data.title,
        description: data.description,
        is_public: data.is_public,
        ...tagPayload,
        generation_mode: data.generation_mode,
        difficulty: data.difficulty,
        density: data.density,
        output_language: data.output_language.trim() || null,
        custom_instructions: data.custom_instructions.trim() || null,
        ...(inputMode.value === 'upload' ? { source_file: data.source_file } : { raw_notes: data.raw_notes }),
    })).post('/decks', {
        forceFormData: true,
        queryStringArrayFormat: 'brackets',
    });
}
</script>

<template>
    <Head title="Create Study Deck" />
    <div class="mx-auto max-w-4xl">
        <div class="flex flex-wrap items-end justify-between gap-3">
            <div>
                <Link
                    href="/dashboard"
                    prefetch
                    class="inline-flex items-center gap-1 text-xs font-medium text-muted-foreground hover:text-foreground"
                >
                    <ArrowLeft class="size-3.5" />
                    Back to Decks
                </Link>
                <h1 class="mt-1 text-2xl font-bold tracking-tight text-foreground">Create a Study Deck</h1>
                <p class="mt-0.5 text-sm text-muted-foreground">
                    Paste Markdown notes, upload a PDF, DOCX, PPT/PPTX, or TXT file, snap or upload photos of your
                    notes, or import flashcards and quiz questions directly from JSON.
                </p>
            </div>
        </div>

        <form class="mt-5" @submit.prevent="submit">
            <Card class="gap-5 py-5 shadow-xs sm:py-6">
                <CardContent class="flex flex-col gap-5 px-4 sm:px-6">
                    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                        <div class="flex flex-col gap-1.5">
                            <Label for="title">
                                Deck Title
                                <span v-if="inputMode === 'import'" class="font-normal text-muted-foreground">
                                    (optional if in JSON)
                                </span>
                            </Label>
                            <Input
                                id="title"
                                v-model="form.title"
                                type="text"
                                :required="inputMode !== 'import'"
                                :aria-invalid="Boolean(form.errors.title)"
                                placeholder="e.g., Operating Systems — Virtual Memory"
                            />
                            <p v-if="form.errors.title" class="text-xs text-destructive">{{ form.errors.title }}</p>
                        </div>

                        <div class="flex flex-col gap-1.5">
                            <Label for="tag_ids">
                                Tags / Classifications <span class="font-normal text-muted-foreground">(optional)</span>
                            </Label>
                            <TagCombobox
                                id="tag_ids"
                                v-model="form.tag_ids"
                                :tags="availableTags"
                                :disabled="form.processing"
                                :invalid="Boolean(form.errors.tag_ids)"
                                @created="handleTagCreated"
                            />
                            <p v-if="form.errors.tag_ids" class="text-xs text-destructive">
                                {{ form.errors.tag_ids }}
                            </p>
                        </div>

                        <div class="flex flex-col gap-1.5 sm:col-span-2">
                            <Label for="description">
                                Description <span class="font-normal text-muted-foreground">(optional)</span>
                            </Label>
                            <Input
                                id="description"
                                v-model="form.description"
                                type="text"
                                :aria-invalid="Boolean(form.errors.description)"
                                placeholder="Lecture 6 slides and reading notes"
                            />
                            <p v-if="form.errors.description" class="text-xs text-destructive">
                                {{ form.errors.description }}
                            </p>
                        </div>

                        <div
                            class="flex items-center justify-between gap-4 rounded-lg border border-border bg-muted/25 px-3.5 py-3 sm:col-span-2"
                        >
                            <div class="flex min-w-0 items-start gap-2.5">
                                <Globe v-if="form.is_public" class="mt-0.5 size-4 shrink-0 text-primary" />
                                <Lock v-else class="mt-0.5 size-4 shrink-0 text-muted-foreground" />
                                <div class="min-w-0">
                                    <Label for="create_is_public" class="cursor-pointer text-xs font-semibold">
                                        {{
                                            form.is_public
                                                ? 'Public Deck (Shared with everyone)'
                                                : 'Private Deck (Only you)'
                                        }}
                                    </Label>
                                    <p class="mt-0.5 text-[11px] text-muted-foreground">
                                        {{
                                            form.is_public
                                                ? 'Visible in the Public Library. Anyone can study, quiz, or copy it; only you or an admin can delete it.'
                                                : 'Tied to your account by default. You can make it public anytime.'
                                        }}
                                    </p>
                                </div>
                            </div>
                            <Switch
                                id="create_is_public"
                                :model-value="form.is_public"
                                aria-label="Make deck public"
                                @update:model-value="form.is_public = Boolean($event)"
                            />
                        </div>

                        <template v-if="inputMode !== 'import'">
                            <Alert
                                v-if="!props.ai_configured || aiConfigurationError"
                                variant="destructive"
                                class="sm:col-span-2"
                            >
                                <AlertCircle class="size-4" />
                                <AlertTitle>AI generation unavailable</AlertTitle>
                                <AlertDescription>
                                    {{
                                        aiConfigurationError ??
                                        'AI generation is not configured yet. Please contact an administrator.'
                                    }}
                                    <Link
                                        v-if="isAdmin"
                                        href="/admin/ai-settings"
                                        class="ml-1 font-medium underline underline-offset-4 hover:text-foreground"
                                    >
                                        Configure AI Settings
                                    </Link>
                                </AlertDescription>
                            </Alert>

                            <div class="flex flex-col gap-1.5 sm:col-span-2">
                                <Label>What to Generate</Label>
                                <div
                                    role="radiogroup"
                                    aria-label="What to Generate"
                                    class="grid grid-cols-1 gap-2.5 sm:grid-cols-3"
                                >
                                    <button
                                        v-for="option in generationModeOptions"
                                        :key="option.value"
                                        type="button"
                                        role="radio"
                                        :aria-checked="form.generation_mode === option.value"
                                        class="flex items-start gap-2.5 rounded-lg border px-3.5 py-2.5 text-left transition-all duration-150 active:scale-[0.99]"
                                        :class="
                                            form.generation_mode === option.value
                                                ? 'border-primary bg-accent-tint/50 text-foreground ring-1 ring-primary/25 shadow-xs'
                                                : 'border-border bg-card text-muted-foreground hover:border-foreground/50 hover:text-foreground'
                                        "
                                        @click="form.generation_mode = option.value"
                                    >
                                        <component
                                            :is="option.icon"
                                            class="mt-0.5 size-4 shrink-0"
                                            :class="form.generation_mode === option.value ? 'text-primary' : ''"
                                        />
                                        <span class="flex flex-col gap-0.5">
                                            <span class="text-xs font-semibold text-foreground">
                                                {{ option.label }}
                                            </span>
                                            <span class="text-[11px] text-muted-foreground">
                                                {{ option.description }}
                                            </span>
                                        </span>
                                    </button>
                                </div>
                                <p v-if="form.errors.generation_mode" class="text-xs text-destructive">
                                    {{ form.errors.generation_mode }}
                                </p>
                            </div>

                            <!-- Generation Controls -->
                            <div
                                class="flex flex-col gap-3.5 rounded-lg border border-border bg-muted/25 p-3.5 sm:col-span-2"
                            >
                                <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                    <div class="flex flex-col gap-1.5">
                                        <Label class="text-xs">Difficulty Level</Label>
                                        <div class="grid grid-cols-3 gap-1.5">
                                            <Button
                                                v-for="opt in difficultyOptions"
                                                :key="opt.value"
                                                type="button"
                                                size="xs"
                                                :variant="form.difficulty === opt.value ? 'default' : 'outline'"
                                                :title="opt.hint"
                                                @click="form.difficulty = opt.value"
                                            >
                                                {{ opt.label }}
                                            </Button>
                                        </div>
                                        <p class="text-[11px] text-muted-foreground">
                                            {{ difficultyOptions.find((o) => o.value === form.difficulty)?.hint }}
                                        </p>
                                    </div>

                                    <div class="flex flex-col gap-1.5">
                                        <Label class="text-xs">Coverage Density</Label>
                                        <div class="grid grid-cols-3 gap-1.5">
                                            <Button
                                                v-for="opt in densityOptions"
                                                :key="opt.value"
                                                type="button"
                                                size="xs"
                                                :variant="form.density === opt.value ? 'default' : 'outline'"
                                                :title="opt.hint"
                                                @click="form.density = opt.value"
                                            >
                                                {{ opt.label }}
                                            </Button>
                                        </div>
                                        <p class="text-[11px] text-muted-foreground">
                                            {{ densityOptions.find((o) => o.value === form.density)?.hint }}
                                        </p>
                                    </div>
                                </div>

                                <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                    <div class="flex flex-col gap-1.5">
                                        <Label for="output_language" class="text-xs">Output Language</Label>
                                        <div class="flex flex-wrap gap-1">
                                            <button
                                                v-for="preset in languagePresets"
                                                :key="preset.label"
                                                type="button"
                                                class="rounded-md border px-2 py-0.5 text-[11px] font-medium transition"
                                                :class="
                                                    form.output_language === preset.value
                                                        ? 'border-primary bg-primary text-primary-foreground'
                                                        : 'border-border bg-card text-muted-foreground hover:text-foreground'
                                                "
                                                @click="form.output_language = preset.value"
                                            >
                                                {{ preset.label }}
                                            </button>
                                        </div>
                                        <Input
                                            id="output_language"
                                            v-model="form.output_language"
                                            type="text"
                                            maxlength="60"
                                            placeholder="Or type a custom language (e.g., Cebuano, Japanese)"
                                            class="h-8 text-xs"
                                        />
                                    </div>

                                    <div class="flex flex-col gap-1.5">
                                        <Label for="custom_instructions" class="text-xs">
                                            Custom Focus Instructions
                                            <span class="font-normal text-muted-foreground">(optional)</span>
                                        </Label>
                                        <Textarea
                                            id="custom_instructions"
                                            v-model="form.custom_instructions"
                                            rows="2"
                                            maxlength="500"
                                            placeholder="e.g., Emphasize clinical scenarios, formulas, and common exam traps"
                                            class="text-xs"
                                        />
                                    </div>
                                </div>
                            </div>
                        </template>
                    </div>

                    <Tabs :model-value="inputMode" @update:model-value="handleModeChange">
                        <TabsList class="grid h-auto w-full grid-cols-2 sm:grid-cols-4">
                            <TabsTrigger
                                value="paste"
                                class="gap-1 px-1.5 text-xs sm:gap-1.5 sm:px-2.5 sm:text-sm [&_svg]:hidden min-[400px]:[&_svg]:inline-block"
                            >
                                <FileText />
                                <span class="truncate">Paste Notes</span>
                            </TabsTrigger>
                            <TabsTrigger
                                value="upload"
                                class="gap-1 px-1.5 text-xs sm:gap-1.5 sm:px-2.5 sm:text-sm [&_svg]:hidden min-[400px]:[&_svg]:inline-block"
                            >
                                <Upload />
                                <span class="truncate">Upload File</span>
                            </TabsTrigger>
                            <TabsTrigger
                                value="photos"
                                class="gap-1 px-1.5 text-xs sm:gap-1.5 sm:px-2.5 sm:text-sm [&_svg]:hidden min-[400px]:[&_svg]:inline-block"
                            >
                                <Images />
                                <span class="truncate">Photos</span>
                            </TabsTrigger>
                            <TabsTrigger
                                value="import"
                                class="gap-1 px-1.5 text-xs sm:gap-1.5 sm:px-2.5 sm:text-sm [&_svg]:hidden min-[400px]:[&_svg]:inline-block"
                            >
                                <FileJson />
                                <span class="truncate">Import Cards</span>
                            </TabsTrigger>
                        </TabsList>

                        <TabsContent value="paste" class="mt-4 flex flex-col gap-1.5">
                            <Label for="raw_notes">Study Notes</Label>
                            <Textarea
                                id="raw_notes"
                                v-model="form.raw_notes"
                                rows="11"
                                :aria-invalid="Boolean(form.errors.raw_notes)"
                                placeholder="Paste your lecture notes, textbook excerpts, or Markdown outline here..."
                                class="font-mono text-sm"
                            />
                            <div
                                class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 text-xs text-muted-foreground"
                            >
                                <span>Long notes are automatically chunked for reliable study card generation.</span>
                                <span class="font-mono">{{ form.raw_notes.length.toLocaleString() }} chars</span>
                            </div>
                            <p v-if="form.errors.raw_notes" class="text-xs text-destructive">
                                {{ form.errors.raw_notes }}
                            </p>
                        </TabsContent>

                        <TabsContent value="upload" class="mt-4 flex flex-col gap-1.5">
                            <div
                                class="la-trigger flex flex-col items-center justify-center rounded-lg border-2 border-dashed p-6 text-center transition-all duration-200 sm:p-10"
                                :class="
                                    isDragging
                                        ? 'scale-[1.01] border-primary bg-accent-tint/50'
                                        : 'border-border bg-muted/40 hover:border-accent-border'
                                "
                                @dragover.prevent="isDragging = true"
                                @dragleave.prevent="isDragging = false"
                                @drop.prevent="handleDrop"
                            >
                                <Upload :animate="isDragging" class="size-7 text-muted-foreground" />
                                <p
                                    class="mt-2.5 text-sm font-semibold text-foreground"
                                    :class="form.source_file ? 'break-all' : ''"
                                >
                                    {{
                                        form.source_file
                                            ? form.source_file.name
                                            : 'Drag & drop a PDF, DOCX, PPT/PPTX, TXT, or MD file here'
                                    }}
                                </p>
                                <p class="mt-1 text-xs text-muted-foreground">
                                    Up to 25 MB · Extracted locally on your machine
                                </p>
                                <label
                                    class="mt-4 inline-flex cursor-pointer items-center rounded-md border border-border bg-card px-4 py-2 text-xs font-medium text-foreground shadow-2xs transition hover:bg-accent"
                                >
                                    Browse File
                                    <input
                                        type="file"
                                        accept=".pdf,.docx,.pptx,.ppt,.txt,.md"
                                        class="sr-only"
                                        @change="handleFileSelect"
                                    />
                                </label>
                            </div>
                            <p v-if="form.errors.source_file || form.errors.raw_notes" class="text-xs text-destructive">
                                {{ form.errors.source_file ?? form.errors.raw_notes }}
                            </p>
                        </TabsContent>

                        <TabsContent value="photos" class="mt-4 flex flex-col gap-3">
                            <div
                                class="la-trigger flex flex-col items-center justify-center rounded-lg border-2 border-dashed p-5 text-center transition-all duration-200 sm:p-8"
                                :class="
                                    isDraggingPhotos
                                        ? 'scale-[1.01] border-primary bg-accent-tint/50'
                                        : 'border-border bg-muted/40 hover:border-accent-border'
                                "
                                @dragover.prevent="isDraggingPhotos = true"
                                @dragleave.prevent="isDraggingPhotos = false"
                                @drop.prevent="handlePhotoDrop"
                            >
                                <Images :animate="isDraggingPhotos" class="size-7 text-muted-foreground" />
                                <p class="mt-2.5 text-sm font-semibold text-foreground">
                                    Drag & drop one or more photos here
                                </p>
                                <p class="mt-1 text-xs text-muted-foreground">
                                    Up to {{ MAX_PHOTOS_PER_DECK }} JPEG, PNG, or WebP photos · Auto-resized in your
                                    browser for fast AI vision processing
                                </p>
                                <div class="mt-4 flex flex-wrap items-center justify-center gap-2">
                                    <label
                                        class="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-border bg-card px-4 py-2 text-xs font-medium text-foreground shadow-2xs transition hover:bg-accent"
                                    >
                                        <Images class="size-3.5" />
                                        Add Photos
                                        <input
                                            type="file"
                                            accept="image/jpeg,image/png,image/webp,image/*"
                                            multiple
                                            class="sr-only"
                                            @change="handlePhotoInputSelect"
                                        />
                                    </label>
                                    <label
                                        class="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-border bg-card px-4 py-2 text-xs font-medium text-foreground shadow-2xs transition hover:bg-accent"
                                    >
                                        <Camera class="size-3.5" />
                                        Take Photo
                                        <input
                                            type="file"
                                            accept="image/*"
                                            capture="environment"
                                            class="sr-only"
                                            @change="handlePhotoInputSelect"
                                        />
                                    </label>
                                </div>
                            </div>

                            <div
                                v-if="photoItems.length > 0 || optimizingPhotos"
                                class="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground"
                            >
                                <div class="flex flex-wrap items-center gap-2">
                                    <span class="font-medium text-foreground">
                                        {{ photoItems.length }} / {{ MAX_PHOTOS_PER_DECK }} photos
                                    </span>
                                    <span v-if="photoItems.length > 0" class="font-mono">
                                        {{ formatBytes(totalOptimizedPhotoBytes) }}
                                        <template v-if="totalOriginalPhotoBytes > totalOptimizedPhotoBytes">
                                            (from {{ formatBytes(totalOriginalPhotoBytes) }})
                                        </template>
                                    </span>
                                    <span v-if="optimizingPhotos" class="inline-flex items-center gap-1 text-primary">
                                        <Loader2 class="size-3 animate-spin" />
                                        Optimizing…
                                    </span>
                                </div>
                                <Button
                                    v-if="photoItems.length > 0"
                                    type="button"
                                    variant="ghost"
                                    size="xs"
                                    :disabled="optimizingPhotos || form.processing"
                                    @click="clearPhotos"
                                >
                                    Clear all
                                </Button>
                            </div>

                            <div
                                v-if="photoItems.length > 0"
                                class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4"
                            >
                                <div
                                    v-for="(item, index) in photoItems"
                                    :key="item.id"
                                    draggable="true"
                                    class="group relative flex flex-col overflow-hidden rounded-lg border border-border bg-card shadow-2xs transition"
                                    :class="draggedPhotoIndex === index ? 'opacity-60 ring-2 ring-primary' : ''"
                                    @dragstart="handlePhotoDragStart(index)"
                                    @dragover.prevent="handlePhotoDragOver(index)"
                                    @dragend="handlePhotoDragEnd"
                                >
                                    <div class="relative aspect-[4/3] w-full overflow-hidden bg-muted">
                                        <img
                                            :src="item.previewUrl"
                                            :alt="`Photo ${index + 1}: ${item.originalName}`"
                                            class="size-full object-cover"
                                        />
                                        <span
                                            class="absolute top-1.5 left-1.5 rounded bg-background/90 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-foreground shadow-2xs"
                                        >
                                            {{ index + 1 }}
                                        </span>
                                        <button
                                            type="button"
                                            class="absolute top-1.5 right-1.5 flex size-6 items-center justify-center rounded bg-background/90 text-muted-foreground shadow-2xs transition hover:bg-destructive hover:text-destructive-foreground"
                                            :aria-label="`Remove ${item.originalName}`"
                                            @click="removePhoto(index)"
                                        >
                                            <X class="size-3.5" />
                                        </button>
                                    </div>
                                    <div class="flex items-center justify-between gap-1 px-2 py-1.5">
                                        <div class="min-w-0">
                                            <p class="truncate text-[11px] font-medium text-foreground">
                                                {{ item.originalName }}
                                            </p>
                                            <p class="font-mono text-[10px] text-muted-foreground">
                                                {{ formatBytes(item.optimizedBytes) }}
                                            </p>
                                        </div>
                                        <div class="flex shrink-0 items-center gap-0.5">
                                            <button
                                                type="button"
                                                class="flex size-5 items-center justify-center rounded text-muted-foreground transition hover:bg-accent hover:text-foreground disabled:opacity-30"
                                                :disabled="index === 0"
                                                :aria-label="`Move photo ${index + 1} earlier`"
                                                @click="movePhoto(index, index - 1)"
                                            >
                                                <ChevronUp class="size-3.5 -rotate-90" />
                                            </button>
                                            <button
                                                type="button"
                                                class="flex size-5 items-center justify-center rounded text-muted-foreground transition hover:bg-accent hover:text-foreground disabled:opacity-30"
                                                :disabled="index === photoItems.length - 1"
                                                :aria-label="`Move photo ${index + 1} later`"
                                                @click="movePhoto(index, index + 1)"
                                            >
                                                <ChevronDown class="size-3.5 -rotate-90" />
                                            </button>
                                        </div>
                                    </div>
                                </div>
                            </div>

                            <p v-if="photoClientError || photoServerError" class="text-xs text-destructive">
                                {{ photoClientError ?? photoServerError }}
                            </p>
                        </TabsContent>

                        <TabsContent value="import" class="mt-4 flex flex-col gap-4">
                            <div class="flex flex-wrap items-center justify-between gap-2">
                                <p class="text-xs text-muted-foreground">
                                    Accepts GabayAI JSON (<code>cards</code> / <code>quiz_questions</code>), CSV, TSV,
                                    or Anki tab-separated files.
                                </p>
                                <Tabs :model-value="jsonInputMode" @update:model-value="handleJsonInputModeChange">
                                    <TabsList class="h-8">
                                        <TabsTrigger value="file" class="text-xs">Upload File</TabsTrigger>
                                        <TabsTrigger value="paste" class="text-xs">Paste Text / JSON</TabsTrigger>
                                    </TabsList>
                                </Tabs>
                            </div>

                            <div v-if="jsonInputMode === 'file'" class="flex flex-col gap-1.5">
                                <div
                                    class="la-trigger flex flex-col items-center justify-center rounded-lg border-2 border-dashed p-6 text-center transition-all duration-200 sm:p-10"
                                    :class="
                                        isDraggingJson
                                            ? 'scale-[1.01] border-primary bg-accent-tint/50'
                                            : 'border-border bg-muted/40 hover:border-accent-border'
                                    "
                                    @dragover.prevent="isDraggingJson = true"
                                    @dragleave.prevent="isDraggingJson = false"
                                    @drop.prevent="handleJsonDrop"
                                >
                                    <FileJson :animate="isDraggingJson" class="size-7 text-muted-foreground" />
                                    <p
                                        class="mt-2.5 text-sm font-semibold text-foreground"
                                        :class="form.cards_file ? 'break-all' : ''"
                                    >
                                        {{
                                            form.cards_file
                                                ? form.cards_file.name
                                                : 'Drag & drop a .json, .csv, .tsv, or Anki .txt file here'
                                        }}
                                    </p>
                                    <p class="mt-1 text-xs text-muted-foreground">
                                        Up to 5 MB · Deck is ready to study immediately
                                    </p>
                                    <label
                                        class="mt-4 inline-flex cursor-pointer items-center rounded-md border border-border bg-card px-4 py-2 text-xs font-medium text-foreground shadow-2xs transition hover:bg-accent"
                                    >
                                        Browse Import File
                                        <input
                                            type="file"
                                            accept=".json,.csv,.tsv,.txt,application/json,text/csv,text/tab-separated-values"
                                            class="sr-only"
                                            @change="handleJsonFileSelect"
                                        />
                                    </label>
                                </div>
                                <p
                                    v-if="form.errors.cards_file || form.errors.cards_json"
                                    class="text-xs text-destructive"
                                >
                                    {{ form.errors.cards_file ?? form.errors.cards_json }}
                                </p>
                            </div>

                            <div v-else class="flex flex-col gap-1.5">
                                <Label for="cards_json">Cards / Quiz JSON, CSV, or Anki TSV</Label>
                                <Textarea
                                    id="cards_json"
                                    v-model="form.cards_json"
                                    rows="11"
                                    :aria-invalid="
                                        Boolean(
                                            form.errors.cards_json ||
                                            (form.errors as Record<string, string | undefined>).cards_text,
                                        )
                                    "
                                    placeholder="Paste JSON, CSV (front,back,hint), or Anki tab-separated lines…"
                                    class="font-mono text-xs"
                                />
                                <p
                                    v-if="
                                        form.errors.cards_json ||
                                        (form.errors as Record<string, string | undefined>).cards_text
                                    "
                                    class="text-xs text-destructive"
                                >
                                    {{
                                        form.errors.cards_json ??
                                        (form.errors as Record<string, string | undefined>).cards_text
                                    }}
                                </p>
                            </div>
                        </TabsContent>
                    </Tabs>
                </CardContent>

                <CardFooter
                    class="flex flex-col-reverse gap-2 border-t border-border px-4 pt-4 sm:flex-row sm:items-center sm:justify-end sm:gap-2.5 sm:px-6"
                >
                    <Button as-child variant="outline" class="w-full sm:w-auto">
                        <Link href="/dashboard" prefetch>Cancel</Link>
                    </Button>
                    <Button type="submit" class="w-full sm:w-auto" :disabled="form.processing || optimizingPhotos">
                        <Loader2 v-if="form.processing || optimizingPhotos" class="animate-spin" />
                        {{ submitButtonLabel }}
                    </Button>
                </CardFooter>
            </Card>
        </form>
    </div>
</template>
