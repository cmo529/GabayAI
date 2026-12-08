<script setup lang="ts">
import { Head, Link, useForm } from '@inertiajs/vue3';
import {
    AlertCircle,
    ArrowLeft,
    BookOpen,
    Camera,
    ChevronDown,
    ChevronUp,
    Cloud,
    FileJson,
    FileText,
    HelpCircle,
    Images,
    Layers,
    Loader2,
    Server,
    Upload,
    X,
} from '@/components/icons';
import { computed, onUnmounted, ref, watch } from 'vue';

import { Alert, AlertDescription } from '@/components/ui/alert';
import TagCombobox from '@/components/TagCombobox.vue';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardFooter } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import { MAX_PHOTOS_PER_DECK, type OptimizedPhoto, formatBytes, optimizePhotoForUpload } from '@/lib/photoOptimizer';
import type {
    AiProvider,
    CreateProviderModels,
    GenerationMode,
    GoogleAiModel,
    OllamaModel,
    TagSummary,
} from '@/types/gabay';

const props = defineProps<{
    default_provider: AiProvider;
    default_model: string;
    ollama_base_url: string;
    ollama_default_model: string;
    google_ai_default_model: string;
    google_ai_configured: boolean;
    provider_models?: CreateProviderModels;
    initial_mode?: 'paste' | 'upload' | 'photos' | 'import';
    tags: TagSummary[];
    initial_tag_id?: number | null;
}>();

const { notifyApiError } = useToast();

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

const ollamaModels = ref<OllamaModel[]>(props.provider_models?.ollama_models ?? []);
const googleModels = ref<GoogleAiModel[]>(props.provider_models?.google_models ?? []);
const fetchedOllama = ref(props.default_provider === 'ollama' && props.provider_models !== undefined);
const fetchedGoogle = ref(props.default_provider === 'google_ai_studio' && props.provider_models !== undefined);
const loadingModels = ref(false);
const providerModelError = ref<string | null>(props.provider_models?.error ?? null);
let modelFetchController: AbortController | null = null;

watch(
    () => props.provider_models,
    (data) => {
        if (!data) return;
        if (data.provider === 'ollama') {
            ollamaModels.value = Array.isArray(data.ollama_models) ? data.ollama_models : [];
            fetchedOllama.value = true;
        } else {
            googleModels.value = Array.isArray(data.google_models) ? data.google_models : [];
            fetchedGoogle.value = true;
        }

        if (data.error) {
            if (form.ai_provider === data.provider) {
                providerModelError.value = data.error;
            }
            notifyApiError(data.error, {
                fallbackTitle:
                    data.provider === 'google_ai_studio' ? 'Google AI Studio error' : 'Ollama connection error',
                key: `create-models-${data.provider}`,
            });
        } else if (form.ai_provider === data.provider) {
            providerModelError.value = null;
        }
    },
    { immediate: true },
);

const form = useForm<{
    title: string;
    description: string;
    tag_id: number | null;
    tag_name?: string;
    ai_provider: AiProvider;
    model_name: string;
    generation_mode: GenerationMode;
    raw_notes: string;
    source_file: File | null;
    photos: File[];
    cards_json: string;
    cards_file: File | null;
}>({
    title: '',
    description: '',
    tag_id: props.initial_tag_id ?? null,
    ai_provider: props.default_provider,
    model_name: props.default_model,
    generation_mode: 'both',
    raw_notes: '',
    source_file: null,
    photos: [],
    cards_json: '',
    cards_file: null,
});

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
    form.clearErrors('tag_id', 'tag_name');
}

const generationModeOptions: Array<{
    value: GenerationMode;
    label: string;
    description: string;
    icon: typeof Layers;
}> = [
    {
        value: 'both',
        label: 'Both (Deck & Quiz)',
        description: 'Flashcards + adaptive quiz (MCQ, multi-answer, T/F, matching)',
        icon: Layers,
    },
    {
        value: 'flashcards_only',
        label: 'Deck Only (Flashcards)',
        description: 'Spaced-repetition flashcards only',
        icon: BookOpen,
    },
    {
        value: 'quiz_only',
        label: 'Quiz Only',
        description: 'MCQ, multi-answer, T/F, and matching questions',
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
        return 'Import Deck from JSON';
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

const ollamaModelOptions = computed(() => {
    if (
        form.ai_provider === 'ollama' &&
        form.model_name.trim() &&
        !ollamaModels.value.some((m) => m.name === form.model_name.trim())
    ) {
        return [{ name: form.model_name.trim(), size: 0, modified_at: '' }, ...ollamaModels.value];
    }
    return ollamaModels.value;
});

const googleModelOptions = computed(() => {
    if (
        form.ai_provider === 'google_ai_studio' &&
        form.model_name.trim() &&
        !googleModels.value.some((m) => m.name === form.model_name.trim())
    ) {
        return [
            {
                name: form.model_name.trim(),
                display_name: form.model_name.trim(),
                description: '',
                input_token_limit: 0,
                output_token_limit: 0,
            },
            ...googleModels.value,
        ];
    }
    return googleModels.value;
});

const isWaitingInitialModels = computed(
    () =>
        inputMode.value !== 'import' &&
        form.ai_provider === props.default_provider &&
        props.provider_models === undefined &&
        (props.default_provider === 'ollama' || props.google_ai_configured),
);

async function handleProviderChange(value: unknown): Promise<void> {
    if (value !== 'ollama' && value !== 'google_ai_studio') return;
    const provider: AiProvider = value;
    if (form.ai_provider === provider) return;

    modelFetchController?.abort();
    modelFetchController = null;
    loadingModels.value = false;
    providerModelError.value = null;

    form.ai_provider = provider;
    form.clearErrors('ai_provider', 'model_name');
    form.model_name = provider === 'ollama' ? props.ollama_default_model : props.google_ai_default_model;

    if (provider === 'ollama' && !fetchedOllama.value) {
        const controller = new AbortController();
        modelFetchController = controller;
        loadingModels.value = true;
        try {
            const response = await fetch('/settings/ollama-models', {
                headers: { Accept: 'application/json' },
                signal: controller.signal,
            });
            if (!response.ok) {
                const message = await extractResponseErrorMessage(response, 'Failed to fetch Ollama models');
                if (!controller.signal.aborted && form.ai_provider === provider) {
                    providerModelError.value = message;
                    notifyApiError(message, {
                        fallbackTitle: 'Ollama connection error',
                        key: 'create-models-ollama',
                    });
                }
                return;
            }
            const payload = (await response.json()) as {
                connected: boolean;
                models?: OllamaModel[];
                error?: string | null;
            };
            if (controller.signal.aborted || form.ai_provider !== provider) {
                return;
            }
            ollamaModels.value = Array.isArray(payload.models) ? payload.models : [];
            fetchedOllama.value = true;
            if (!payload.connected && payload.error) {
                providerModelError.value = payload.error;
                notifyApiError(payload.error, {
                    fallbackTitle: 'Ollama connection error',
                    key: 'create-models-ollama',
                });
            } else if (
                payload.connected &&
                ollamaModels.value.length > 0 &&
                !ollamaModels.value.some((m) => m.name === form.model_name)
            ) {
                form.model_name = ollamaModels.value[0].name;
            }
        } catch (err) {
            if (err instanceof DOMException && err.name === 'AbortError') {
                return;
            }
            const message = parseUnknownErrorMessage(err, 'Failed to fetch Ollama models.');
            if (form.ai_provider === provider) {
                providerModelError.value = message;
                notifyApiError(message, {
                    fallbackTitle: 'Ollama connection error',
                    key: 'create-models-ollama',
                });
            }
        } finally {
            if (modelFetchController === controller) {
                modelFetchController = null;
                loadingModels.value = false;
            }
        }
    } else if (provider === 'google_ai_studio' && !fetchedGoogle.value && props.google_ai_configured) {
        const controller = new AbortController();
        modelFetchController = controller;
        loadingModels.value = true;
        try {
            const response = await fetch('/settings/google-ai-models', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                    'X-XSRF-TOKEN': readXsrfToken(),
                },
                signal: controller.signal,
                body: JSON.stringify({ api_key: null }),
            });
            if (!response.ok) {
                const message = await extractResponseErrorMessage(response, 'Failed to fetch Gemini models');
                if (!controller.signal.aborted && form.ai_provider === provider) {
                    providerModelError.value = message;
                    notifyApiError(message, {
                        fallbackTitle: 'Google AI Studio error',
                        key: 'create-models-google_ai_studio',
                    });
                }
                return;
            }
            const payload = (await response.json()) as {
                connected: boolean;
                models?: GoogleAiModel[];
                error?: string | null;
            };
            if (controller.signal.aborted || form.ai_provider !== provider) {
                return;
            }
            googleModels.value = Array.isArray(payload.models) ? payload.models : [];
            fetchedGoogle.value = true;
            if (!payload.connected && payload.error) {
                providerModelError.value = payload.error;
                notifyApiError(payload.error, {
                    fallbackTitle: 'Google AI Studio error',
                    key: 'create-models-google_ai_studio',
                });
            } else if (
                payload.connected &&
                googleModels.value.length > 0 &&
                !googleModels.value.some((m) => m.name === form.model_name)
            ) {
                const preferred =
                    googleModels.value.find((m) => m.name === 'gemini-2.5-flash') ??
                    googleModels.value.find((m) => m.name.includes('flash')) ??
                    googleModels.value[0];
                form.model_name = preferred.name;
            }
        } catch (err) {
            if (err instanceof DOMException && err.name === 'AbortError') {
                return;
            }
            const message = parseUnknownErrorMessage(err, 'Failed to fetch Gemini models.');
            if (form.ai_provider === provider) {
                providerModelError.value = message;
                notifyApiError(message, {
                    fallbackTitle: 'Google AI Studio error',
                    key: 'create-models-google_ai_studio',
                });
            }
        } finally {
            if (modelFetchController === controller) {
                modelFetchController = null;
                loadingModels.value = false;
            }
        }
    }
}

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
    modelFetchController?.abort();
    modelFetchController = null;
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
        .replace(/\.json$/i, '')
        .replace(/-cards$/i, '')
        .replace(/[_-]+/g, ' ')
        .trim();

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
    const tagPayload = form.tag_id !== null ? { tag_id: form.tag_id } : {};

    if (inputMode.value === 'import') {
        form.transform((data) => ({
            title: data.title,
            description: data.description,
            ...tagPayload,
            ...(jsonInputMode.value === 'file' ? { cards_file: data.cards_file } : { cards_json: data.cards_json }),
        })).post('/decks/import', {
            forceFormData: true,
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
            ...tagPayload,
            ai_provider: data.ai_provider,
            model_name: data.model_name,
            generation_mode: data.generation_mode,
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
        ...tagPayload,
        ai_provider: data.ai_provider,
        model_name: data.model_name,
        generation_mode: data.generation_mode,
        ...(inputMode.value === 'upload' ? { source_file: data.source_file } : { raw_notes: data.raw_notes }),
    })).post('/decks', {
        forceFormData: true,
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
                            <Label for="tag_id">
                                Tag / Classification <span class="font-normal text-muted-foreground">(optional)</span>
                            </Label>
                            <TagCombobox
                                id="tag_id"
                                v-model="form.tag_id"
                                :tags="availableTags"
                                :disabled="form.processing"
                                :invalid="Boolean(form.errors.tag_id || form.errors.tag_name)"
                                @created="handleTagCreated"
                            />
                            <p v-if="form.errors.tag_id || form.errors.tag_name" class="text-xs text-destructive">
                                {{ form.errors.tag_id ?? form.errors.tag_name }}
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

                        <template v-if="inputMode !== 'import'">
                            <div class="flex flex-col gap-1.5">
                                <Label for="ai_provider">AI Provider</Label>
                                <Select :model-value="form.ai_provider" @update:model-value="handleProviderChange">
                                    <SelectTrigger id="ai_provider" class="w-full">
                                        <SelectValue placeholder="Choose an AI provider" />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectGroup>
                                            <SelectItem value="ollama">
                                                <span class="inline-flex items-center gap-2">
                                                    <Server class="size-3.5" />
                                                    Ollama (Local)
                                                </span>
                                            </SelectItem>
                                            <SelectItem value="google_ai_studio">
                                                <span class="inline-flex items-center gap-2">
                                                    <Cloud class="size-3.5" />
                                                    Google AI Studio (Gemini)
                                                </span>
                                            </SelectItem>
                                        </SelectGroup>
                                    </SelectContent>
                                </Select>
                                <p v-if="form.errors.ai_provider" class="text-xs text-destructive">
                                    {{ form.errors.ai_provider }}
                                </p>
                            </div>

                            <div class="flex flex-col gap-1.5">
                                <div class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
                                    <Label for="model_name">
                                        {{ form.ai_provider === 'google_ai_studio' ? 'Gemini Model' : 'Ollama Model' }}
                                    </Label>
                                    <Link
                                        href="/settings"
                                        class="text-xs font-medium text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
                                    >
                                        {{
                                            form.ai_provider === 'google_ai_studio'
                                                ? 'Configure Google AI Studio'
                                                : `Configure Ollama (${ollama_base_url})`
                                        }}
                                    </Link>
                                </div>

                                <div
                                    v-if="loadingModels || isWaitingInitialModels"
                                    class="flex h-9 items-center gap-2 rounded-md border border-input bg-muted/40 px-3 text-xs text-muted-foreground"
                                >
                                    <Loader2 class="size-3.5 animate-spin" />
                                    Loading available models…
                                </div>

                                <template v-else-if="form.ai_provider === 'ollama'">
                                    <Select v-if="ollamaModels.length > 0" v-model="form.model_name">
                                        <SelectTrigger id="model_name" class="w-full">
                                            <SelectValue placeholder="Select an Ollama model" />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectGroup>
                                                <SelectItem
                                                    v-for="m in ollamaModelOptions"
                                                    :key="m.name"
                                                    :value="m.name"
                                                >
                                                    {{ m.name }}
                                                </SelectItem>
                                            </SelectGroup>
                                        </SelectContent>
                                    </Select>
                                    <div v-else class="flex flex-col gap-1.5">
                                        <Input id="model_name" v-model="form.model_name" type="text" />
                                        <p
                                            v-if="providerModelError && form.ai_provider === 'ollama'"
                                            class="text-xs text-destructive"
                                        >
                                            {{ providerModelError }}
                                        </p>
                                        <p v-else class="text-xs text-warning">
                                            Could not fetch models from {{ ollama_base_url }}. Ensure Ollama is running
                                            before generation begins.
                                        </p>
                                    </div>
                                </template>

                                <template v-else>
                                    <Select v-if="googleModels.length > 0" v-model="form.model_name">
                                        <SelectTrigger id="model_name" class="w-full">
                                            <SelectValue placeholder="Select a Gemini model" />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectGroup>
                                                <SelectItem
                                                    v-for="m in googleModelOptions"
                                                    :key="m.name"
                                                    :value="m.name"
                                                >
                                                    {{ m.display_name }}
                                                    <span
                                                        v-if="m.display_name !== m.name"
                                                        class="text-muted-foreground"
                                                    >
                                                        ({{ m.name }})
                                                    </span>
                                                </SelectItem>
                                            </SelectGroup>
                                        </SelectContent>
                                    </Select>
                                    <div v-else class="flex flex-col gap-1.5">
                                        <Input
                                            id="model_name"
                                            v-model="form.model_name"
                                            type="text"
                                            placeholder="gemini-2.5-flash"
                                        />
                                        <p
                                            v-if="providerModelError && form.ai_provider === 'google_ai_studio'"
                                            class="text-xs text-destructive"
                                        >
                                            {{ providerModelError }}
                                        </p>
                                        <p v-else-if="!google_ai_configured" class="text-xs text-warning">
                                            No Google AI Studio API key configured yet.
                                            <Link href="/settings" class="underline hover:text-foreground">
                                                Add your key in Settings
                                            </Link>
                                            before generating.
                                        </p>
                                    </div>
                                </template>

                                <p v-if="form.errors.model_name" class="text-xs text-destructive">
                                    {{ form.errors.model_name }}
                                </p>
                            </div>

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
                                <span class="truncate">Import JSON</span>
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
                            <Alert v-if="form.ai_provider === 'ollama'" class="border-accent-border bg-accent-tint/40">
                                <AlertCircle class="size-4 text-primary" />
                                <AlertDescription class="text-xs text-muted-foreground">
                                    Photo decks require a vision-capable Ollama model (such as
                                    <code class="font-mono text-foreground">gemma3</code>,
                                    <code class="font-mono text-foreground">qwen2.5vl</code>, or
                                    <code class="font-mono text-foreground">llama3.2-vision</code>), or switch to Google
                                    AI Studio (Gemini).
                                </AlertDescription>
                            </Alert>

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
                                    Accepts a GabayAI export file (<code>cards</code> and/or
                                    <code>quiz_questions</code>) or a JSON array.
                                </p>
                                <Tabs :model-value="jsonInputMode" @update:model-value="handleJsonInputModeChange">
                                    <TabsList class="h-8">
                                        <TabsTrigger value="file" class="text-xs">Upload File</TabsTrigger>
                                        <TabsTrigger value="paste" class="text-xs">Paste JSON</TabsTrigger>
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
                                                : 'Drag & drop a .json flashcards or quiz file here'
                                        }}
                                    </p>
                                    <p class="mt-1 text-xs text-muted-foreground">
                                        Up to 5 MB · Deck is ready to study immediately
                                    </p>
                                    <label
                                        class="mt-4 inline-flex cursor-pointer items-center rounded-md border border-border bg-card px-4 py-2 text-xs font-medium text-foreground shadow-2xs transition hover:bg-accent"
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
                                    v-if="form.errors.cards_file || form.errors.cards_json"
                                    class="text-xs text-destructive"
                                >
                                    {{ form.errors.cards_file ?? form.errors.cards_json }}
                                </p>
                            </div>

                            <div v-else class="flex flex-col gap-1.5">
                                <Label for="cards_json">Cards / Quiz JSON</Label>
                                <Textarea
                                    id="cards_json"
                                    v-model="form.cards_json"
                                    rows="11"
                                    :aria-invalid="Boolean(form.errors.cards_json)"
                                    placeholder='{"cards":[{"front":"What is virtual memory?","back":"An abstraction separating logical memory from physical RAM."}],"quiz_questions":[{"question":"Which unit triggers a page fault?","options":["MMU","ALU","DMA","NIC"],"correct_index":0,"rationale":"The MMU detects unmapped virtual addresses."}]}'
                                    class="font-mono text-xs"
                                />
                                <p v-if="form.errors.cards_json" class="text-xs text-destructive">
                                    {{ form.errors.cards_json }}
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
