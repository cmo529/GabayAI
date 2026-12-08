<script setup lang="ts">
import { Deferred, Head, Link, router, useForm } from '@inertiajs/vue3';
import {
    Check,
    CheckCircle2,
    Clock,
    FileUp,
    Folder,
    Images,
    Layers,
    LayoutGrid,
    Loader2,
    Pencil,
    Plus,
    Tag,
    Trash2,
    X,
} from '@/components/icons';
import { computed, ref, watch } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import DeckCard from '@/components/DeckCard.vue';
import TagCombobox from '@/components/TagCombobox.vue';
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
import { Card, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Separator } from '@/components/ui/separator';
import { Skeleton } from '@/components/ui/skeleton';
import { Textarea } from '@/components/ui/textarea';
import { useDeckGenerationMonitor } from '@/composables/useDeckGenerationMonitor';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import type { DashboardStats, DeckSummary, TagSummary } from '@/types/gabay';

const props = defineProps<{
    decks: DeckSummary[];
    tags: TagSummary[];
    stats?: DashboardStats;
}>();

const { notifyApiError, toastSuccess } = useToast();

const VIEW_MODE_STORAGE_KEY = 'gabayai:dashboard-view-mode';

function resolveInitialFilter(tags: TagSummary[]): 'all' | 'untagged' | number {
    if (typeof window === 'undefined') return 'all';
    const raw = new URLSearchParams(window.location.search).get('tag');
    if (!raw) return 'all';
    if (raw === 'untagged') return 'untagged';
    const parsed = Number(raw);
    if (Number.isInteger(parsed) && parsed > 0 && tags.some((tag) => tag.id === parsed)) {
        return parsed;
    }
    return 'all';
}

function resolveInitialViewMode(hasTags: boolean): 'grouped' | 'grid' {
    if (typeof window !== 'undefined') {
        const stored = window.localStorage.getItem(VIEW_MODE_STORAGE_KEY);
        if (stored === 'grouped' || stored === 'grid') {
            return stored;
        }
    }
    return hasTags ? 'grouped' : 'grid';
}

const availableTags = ref<TagSummary[]>([...props.tags]);
const activeFilter = ref<'all' | 'untagged' | number>(resolveInitialFilter(props.tags));
const viewMode = ref<'grouped' | 'grid'>(resolveInitialViewMode(props.tags.length > 0));

watch(
    () => props.tags,
    (nextTags) => {
        availableTags.value = [...nextTags];
        if (typeof activeFilter.value === 'number' && !nextTags.some((tag) => tag.id === activeFilter.value)) {
            activeFilter.value = 'all';
        }
    },
);

function setViewMode(mode: 'grouped' | 'grid'): void {
    viewMode.value = mode;
    if (typeof window !== 'undefined') {
        window.localStorage.setItem(VIEW_MODE_STORAGE_KEY, mode);
    }
}

function handleTagCreated(tag: TagSummary): void {
    if (!availableTags.value.some((existing) => existing.id === tag.id)) {
        availableTags.value = [...availableTags.value, tag];
    }
}

const sortedTags = computed(() =>
    [...availableTags.value].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' })),
);

const tagDeckCounts = computed(() => {
    const counts = new Map<number, number>();
    for (const deck of props.decks) {
        if (deck.tag_id !== null) {
            counts.set(deck.tag_id, (counts.get(deck.tag_id) ?? 0) + 1);
        }
    }
    return counts;
});

const untaggedDecks = computed(() => props.decks.filter((deck) => deck.tag_id === null));

const groupedSections = computed(() => {
    const byTag = new Map<number, DeckSummary[]>();
    for (const deck of props.decks) {
        if (deck.tag_id !== null) {
            const list = byTag.get(deck.tag_id) ?? [];
            list.push(deck);
            byTag.set(deck.tag_id, list);
        }
    }

    return sortedTags.value
        .map((tag) => ({
            id: tag.id,
            name: tag.name,
            decks: byTag.get(tag.id) ?? [],
        }))
        .filter((group) => group.decks.length > 0);
});

const filteredDecks = computed(() => {
    if (activeFilter.value === 'all') return props.decks;
    if (activeFilter.value === 'untagged') return untaggedDecks.value;
    return props.decks.filter((deck) => deck.tag_id === activeFilter.value);
});

const showGroupedView = computed(
    () =>
        activeFilter.value === 'all' &&
        viewMode.value === 'grouped' &&
        availableTags.value.length > 0 &&
        props.decks.length > 0,
);

const activeTagName = computed(() => {
    if (typeof activeFilter.value !== 'number') return null;
    return availableTags.value.find((tag) => tag.id === activeFilter.value)?.name ?? null;
});

const createDeckHref = computed(() =>
    typeof activeFilter.value === 'number' ? `/decks/create?tag=${activeFilter.value}` : '/decks/create',
);

let isReconciling = false;

function reconcileDecks(): void {
    if (isReconciling) return;
    isReconciling = true;
    router.reload({
        only: ['decks', 'tags', 'stats'],
        preserveErrors: true,
        onFinish: () => {
            isReconciling = false;
        },
    });
}

const { slowDeckIds, activeNoticeByDeck } = useDeckGenerationMonitor(() => props.decks, {
    onReconcileActive: reconcileDecks,
});

const deckToDelete = ref<DeckSummary | null>(null);
const deletingDeck = ref(false);
const editingDeck = ref<DeckSummary | null>(null);

const editForm = useForm<{
    title: string;
    description: string;
    tag_id: number | null;
    tag_name?: string;
}>({
    title: '',
    description: '',
    tag_id: null,
});

const manageTagsOpen = ref(false);
const newTagName = ref('');
const newTagError = ref<string | null>(null);
const creatingTag = ref(false);
const renamingTagId = ref<number | null>(null);
const renameValue = ref('');
const renameError = ref<string | null>(null);
const renamingProcessing = ref(false);
const confirmingDeleteTagId = ref<number | null>(null);
const deletingTagId = ref<number | null>(null);

function openEditDialog(deck: DeckSummary): void {
    editingDeck.value = deck;
    editForm.clearErrors();
    editForm.title = deck.title;
    editForm.description = deck.description ?? '';
    editForm.tag_id = deck.tag_id ?? null;
}

function handleEditDialogChange(open: boolean): void {
    if (!open && !editForm.processing) {
        editingDeck.value = null;
        editForm.clearErrors();
    }
}

function submitEdit(): void {
    if (!editingDeck.value) return;
    editForm.put(`/decks/${editingDeck.value.id}`, {
        preserveScroll: true,
        onSuccess: () => {
            editingDeck.value = null;
        },
    });
}

function handleDeleteDialogChange(open: boolean): void {
    if (!open && !deletingDeck.value) {
        deckToDelete.value = null;
    }
}

function confirmDelete(): void {
    if (!deckToDelete.value || deletingDeck.value) return;
    const id = deckToDelete.value.id;
    deletingDeck.value = true;
    router.delete(`/decks/${id}`, {
        preserveScroll: true,
        onFinish: () => {
            deletingDeck.value = false;
            deckToDelete.value = null;
        },
    });
}

function handleManageTagsDialogChange(open: boolean): void {
    manageTagsOpen.value = open;
    if (!open) {
        newTagName.value = '';
        newTagError.value = null;
        renamingTagId.value = null;
        renameValue.value = '';
        renameError.value = null;
        confirmingDeleteTagId.value = null;
    }
}

async function createTagFromModal(): Promise<void> {
    const cleaned = newTagName.value.trim().replace(/\s+/g, ' ');
    if (!cleaned || creatingTag.value) return;

    creatingTag.value = true;
    newTagError.value = null;

    try {
        const response = await fetch('/tags', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
            body: JSON.stringify({ name: cleaned }),
        });

        if (!response.ok) {
            const message = await extractResponseErrorMessage(response, 'Could not create tag.');
            newTagError.value = message;
            return;
        }

        const payload = (await response.json()) as { tag: TagSummary; created: boolean };
        handleTagCreated(payload.tag);
        newTagName.value = '';
        toastSuccess(
            payload.created ? `Created tag "${payload.tag.name}".` : `Tag "${payload.tag.name}" already exists.`,
        );
        router.reload({ only: ['tags'] });
    } catch (err) {
        const message = parseUnknownErrorMessage(err, 'Could not create tag.');
        newTagError.value = message;
        notifyApiError(message, { fallbackTitle: 'Could not create tag' });
    } finally {
        creatingTag.value = false;
    }
}

function startRenamingTag(tag: TagSummary): void {
    renamingTagId.value = tag.id;
    renameValue.value = tag.name;
    renameError.value = null;
    confirmingDeleteTagId.value = null;
}

function cancelRenamingTag(): void {
    renamingTagId.value = null;
    renameValue.value = '';
    renameError.value = null;
}

function submitTagRename(tagId: number): void {
    if (renamingProcessing.value) return;
    const cleaned = renameValue.value.trim().replace(/\s+/g, ' ');
    if (!cleaned) {
        renameError.value = 'Please enter a tag name.';
        return;
    }

    renamingProcessing.value = true;
    renameError.value = null;
    router.put(
        `/tags/${tagId}`,
        { name: cleaned },
        {
            preserveScroll: true,
            onError: (errors) => {
                renameError.value = errors.name ?? 'Could not rename tag.';
            },
            onSuccess: () => {
                cancelRenamingTag();
            },
            onFinish: () => {
                renamingProcessing.value = false;
            },
        },
    );
}

function deleteTagById(tagId: number): void {
    if (deletingTagId.value !== null) return;
    deletingTagId.value = tagId;
    router.delete(`/tags/${tagId}`, {
        preserveScroll: true,
        onSuccess: () => {
            if (activeFilter.value === tagId) {
                activeFilter.value = 'all';
            }
            confirmingDeleteTagId.value = null;
        },
        onFinish: () => {
            deletingTagId.value = null;
        },
    });
}
</script>

<template>
    <Head title="Dashboard" />
    <div class="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
            <h1 class="text-2xl font-bold tracking-tight text-foreground">Your study decks</h1>
            <p class="mt-0.5 text-sm text-muted-foreground">
                Spaced-repetition flashcards and adaptive quizzes powered by Ollama or Google AI Studio.
            </p>
        </div>
        <div class="flex items-center gap-2">
            <Button as-child variant="outline" size="sm">
                <Link href="/decks/create?mode=photos">
                    <Images />
                    From Photos
                </Link>
            </Button>
            <Button as-child variant="outline" size="sm">
                <Link href="/decks/create?mode=import">
                    <FileUp />
                    Import JSON
                </Link>
            </Button>
        </div>
    </div>

    <!-- Studio Summary Rail -->
    <section class="mt-5">
        <Deferred data="stats">
            <template #fallback>
                <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
                    <Skeleton v-for="n in 3" :key="n" class="h-20 rounded-xl" />
                </div>
            </template>

            <div
                class="grid grid-cols-1 divide-y divide-border/80 overflow-hidden rounded-xl border border-border bg-card shadow-xs sm:grid-cols-3 sm:divide-x sm:divide-y-0"
            >
                <div class="la-trigger flex items-center justify-between gap-4 px-4 py-3.5 sm:px-5 sm:py-4">
                    <div>
                        <p class="text-xs font-medium text-muted-foreground">Total decks</p>
                        <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-foreground">
                            {{ stats?.total_decks ?? 0 }}
                        </p>
                    </div>
                    <div
                        class="flex size-10 items-center justify-center rounded-xl border border-accent-border bg-accent-tint text-primary"
                    >
                        <Layers class="size-4" />
                    </div>
                </div>

                <div class="la-trigger flex items-center justify-between gap-4 px-4 py-3.5 sm:px-5 sm:py-4">
                    <div>
                        <p class="text-xs font-medium text-muted-foreground">Due for review</p>
                        <p
                            class="mt-1 font-mono text-2xl font-bold tabular-nums"
                            :class="(stats?.total_due_cards ?? 0) > 0 ? 'text-warning' : 'text-foreground'"
                        >
                            {{ stats?.total_due_cards ?? 0 }}
                        </p>
                    </div>
                    <div
                        class="flex size-10 items-center justify-center rounded-xl border border-warning-border bg-warning-subtle text-warning"
                    >
                        <Clock class="size-4" />
                    </div>
                </div>

                <div class="la-trigger flex items-center justify-between gap-4 px-4 py-3.5 sm:px-5 sm:py-4">
                    <div>
                        <p class="text-xs font-medium text-muted-foreground">Reviewed today</p>
                        <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-success">
                            {{ stats?.reviewed_today ?? 0 }}
                        </p>
                    </div>
                    <div
                        class="flex size-10 items-center justify-center rounded-xl border border-success-border bg-success-subtle text-success"
                    >
                        <CheckCircle2 class="size-4" />
                    </div>
                </div>
            </div>
        </Deferred>
    </section>

    <!-- Tag Filter & Grouping Controls -->
    <section
        v-if="decks.length > 0 || availableTags.length > 0"
        class="mt-5 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between"
    >
        <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="Filter decks by tag">
            <Button
                type="button"
                size="xs"
                :variant="activeFilter === 'all' ? 'default' : 'outline'"
                @click="activeFilter = 'all'"
            >
                All
                <span class="font-mono text-[11px] opacity-80">{{ decks.length }}</span>
            </Button>

            <Button
                v-for="tag in sortedTags"
                :key="tag.id"
                type="button"
                size="xs"
                :variant="activeFilter === tag.id ? 'default' : 'outline'"
                @click="activeFilter = tag.id"
            >
                <Tag />
                <span class="max-w-36 truncate">{{ tag.name }}</span>
                <span class="font-mono text-[11px] opacity-80">{{ tagDeckCounts.get(tag.id) ?? 0 }}</span>
            </Button>

            <Button
                v-if="untaggedDecks.length > 0"
                type="button"
                size="xs"
                :variant="activeFilter === 'untagged' ? 'default' : 'outline'"
                @click="activeFilter = 'untagged'"
            >
                Untagged
                <span class="font-mono text-[11px] opacity-80">{{ untaggedDecks.length }}</span>
            </Button>
        </div>

        <div class="flex shrink-0 items-center gap-2">
            <div
                v-if="availableTags.length > 0 && decks.length > 0 && activeFilter === 'all'"
                class="inline-flex items-center rounded-md border border-border bg-card p-0.5 shadow-2xs"
                role="group"
                aria-label="Deck layout mode"
            >
                <Button
                    type="button"
                    size="xs"
                    :variant="viewMode === 'grouped' ? 'secondary' : 'ghost'"
                    @click="setViewMode('grouped')"
                >
                    <Folder />
                    Grouped
                </Button>
                <Button
                    type="button"
                    size="xs"
                    :variant="viewMode === 'grid' ? 'secondary' : 'ghost'"
                    @click="setViewMode('grid')"
                >
                    <LayoutGrid />
                    Grid
                </Button>
            </div>

            <Button type="button" variant="outline" size="xs" @click="manageTagsOpen = true">
                <Tag />
                Manage tags
            </Button>
        </div>
    </section>

    <!-- Empty State -->
    <Card v-if="decks.length === 0" class="la-trigger mt-6 border-2 border-dashed py-12 text-center shadow-none">
        <CardHeader class="flex flex-col items-center gap-3 text-center">
            <BrandMark size="lg" :show-wordmark="false" />
            <CardTitle class="text-lg">No study decks yet</CardTitle>
            <CardDescription class="max-w-md text-balance">
                Upload a PDF, DOCX, PPT/PPTX, add photos of your notes, or paste lecture notes and GabayAI will generate
                spaced-repetition flashcards and quizzes.
            </CardDescription>
        </CardHeader>
        <CardFooter class="flex-wrap justify-center gap-2.5">
            <Button as-child>
                <Link :href="createDeckHref">
                    <Plus />
                    Create your first deck
                </Link>
            </Button>
            <Button as-child variant="outline">
                <Link href="/decks/create?mode=photos">
                    <Images />
                    From Photos
                </Link>
            </Button>
            <Button as-child variant="outline">
                <Link href="/decks/create?mode=import">
                    <FileUp />
                    Import Cards (JSON)
                </Link>
            </Button>
        </CardFooter>
    </Card>

    <!-- Grouped Deck Sections -->
    <div v-else-if="showGroupedView" class="mt-6 flex flex-col gap-8">
        <section v-for="group in groupedSections" :key="group.id" class="flex flex-col gap-3">
            <div class="flex items-center gap-2.5">
                <div class="flex items-center gap-2">
                    <Tag class="size-4 text-primary" />
                    <h2 class="text-base font-semibold tracking-tight text-foreground">{{ group.name }}</h2>
                    <Badge variant="secondary" class="font-mono text-[11px]">{{ group.decks.length }}</Badge>
                </div>
                <Separator class="flex-1" />
            </div>

            <div class="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
                <DeckCard
                    v-for="deck in group.decks"
                    :key="deck.id"
                    :deck="deck"
                    :show-tag-badge="false"
                    :slow="slowDeckIds.has(deck.id)"
                    :active-notice="activeNoticeByDeck.get(deck.id)"
                    @edit="openEditDialog"
                    @delete="deckToDelete = $event"
                    @select-tag="activeFilter = $event"
                />
            </div>
        </section>

        <section v-if="untaggedDecks.length > 0" class="flex flex-col gap-3">
            <div class="flex items-center gap-2.5">
                <div class="flex items-center gap-2">
                    <h2 class="text-base font-semibold tracking-tight text-muted-foreground">Untagged</h2>
                    <Badge variant="outline" class="font-mono text-[11px]">{{ untaggedDecks.length }}</Badge>
                </div>
                <Separator class="flex-1" />
            </div>

            <div class="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
                <DeckCard
                    v-for="deck in untaggedDecks"
                    :key="deck.id"
                    :deck="deck"
                    :show-tag-badge="false"
                    :slow="slowDeckIds.has(deck.id)"
                    :active-notice="activeNoticeByDeck.get(deck.id)"
                    @edit="openEditDialog"
                    @delete="deckToDelete = $event"
                    @select-tag="activeFilter = $event"
                />
            </div>
        </section>
    </div>

    <!-- Empty Filter State -->
    <Card v-else-if="filteredDecks.length === 0" class="mt-6 border-2 border-dashed py-10 text-center shadow-none">
        <CardHeader class="flex flex-col items-center gap-2 text-center">
            <CardTitle class="text-base">
                {{ activeTagName ? `No decks tagged "${activeTagName}" yet` : 'No decks match this filter' }}
            </CardTitle>
            <CardDescription class="max-w-md text-balance">
                Create a new deck in this classification or edit an existing deck to assign it here.
            </CardDescription>
        </CardHeader>
        <CardFooter class="flex-wrap justify-center gap-2">
            <Button as-child size="sm">
                <Link :href="createDeckHref">
                    <Plus />
                    Create Deck Here
                </Link>
            </Button>
            <Button type="button" variant="outline" size="sm" @click="activeFilter = 'all'">Show All Decks</Button>
        </CardFooter>
    </Card>

    <!-- Flat Deck Cards Grid -->
    <section v-else class="mt-6 grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
        <DeckCard
            v-for="deck in filteredDecks"
            :key="deck.id"
            :deck="deck"
            :show-tag-badge="activeFilter === 'all'"
            :slow="slowDeckIds.has(deck.id)"
            :active-notice="activeNoticeByDeck.get(deck.id)"
            @edit="openEditDialog"
            @delete="deckToDelete = $event"
            @select-tag="activeFilter = $event"
        />
    </section>

    <!-- Edit Deck Dialog -->
    <Dialog :open="editingDeck !== null" @update:open="handleEditDialogChange">
        <DialogContent class="sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Edit study deck</DialogTitle>
                <DialogDescription>Update the title, tag, and description for this deck.</DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submitEdit">
                <div class="flex flex-col gap-1.5">
                    <Label for="edit-deck-title">Deck Title</Label>
                    <Input
                        id="edit-deck-title"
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
                    <Label for="edit-deck-tag">
                        Tag / Classification <span class="font-normal text-muted-foreground">(optional)</span>
                    </Label>
                    <TagCombobox
                        id="edit-deck-tag"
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
                    <Label for="edit-deck-description">
                        Description <span class="font-normal text-muted-foreground">(optional)</span>
                    </Label>
                    <Textarea
                        id="edit-deck-description"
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

    <!-- Manage Tags Dialog -->
    <Dialog :open="manageTagsOpen" @update:open="handleManageTagsDialogChange">
        <DialogContent class="sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Manage tags</DialogTitle>
                <DialogDescription>
                    Create, rename, or remove classifications used to group your study decks.
                </DialogDescription>
            </DialogHeader>

            <div class="flex flex-col gap-4">
                <form class="flex items-start gap-2" @submit.prevent="createTagFromModal">
                    <div class="flex flex-1 flex-col gap-1">
                        <Input
                            v-model="newTagName"
                            type="text"
                            maxlength="60"
                            placeholder="New tag name (e.g., Operating Systems)"
                            :disabled="creatingTag"
                            :aria-invalid="Boolean(newTagError)"
                        />
                        <p v-if="newTagError" class="text-xs text-destructive">{{ newTagError }}</p>
                    </div>
                    <Button type="submit" size="sm" :disabled="creatingTag || !newTagName.trim()">
                        <Loader2 v-if="creatingTag" class="animate-spin" />
                        <Plus v-else />
                        Add
                    </Button>
                </form>

                <Separator />

                <div v-if="sortedTags.length === 0" class="py-6 text-center text-sm text-muted-foreground">
                    No tags yet. Add one above or create one directly while creating a deck.
                </div>

                <ul v-else class="flex max-h-72 flex-col divide-y divide-border overflow-y-auto rounded-md border">
                    <li v-for="tag in sortedTags" :key="tag.id" class="flex flex-col gap-2 px-3 py-2.5">
                        <form
                            v-if="renamingTagId === tag.id"
                            class="flex items-center gap-2"
                            @submit.prevent="submitTagRename(tag.id)"
                        >
                            <Input
                                v-model="renameValue"
                                type="text"
                                maxlength="60"
                                class="h-8 flex-1 text-sm"
                                :disabled="renamingProcessing"
                                :aria-invalid="Boolean(renameError)"
                            />
                            <Button type="submit" size="icon-sm" :disabled="renamingProcessing" aria-label="Save name">
                                <Loader2 v-if="renamingProcessing" class="animate-spin" />
                                <Check v-else />
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon-sm"
                                :disabled="renamingProcessing"
                                aria-label="Cancel rename"
                                @click="cancelRenamingTag"
                            >
                                <X />
                            </Button>
                        </form>
                        <p v-if="renamingTagId === tag.id && renameError" class="text-xs text-destructive">
                            {{ renameError }}
                        </p>

                        <div v-else-if="renamingTagId !== tag.id" class="flex items-center justify-between gap-2">
                            <div class="flex min-w-0 items-center gap-2">
                                <Tag class="size-3.5 shrink-0 text-muted-foreground" />
                                <span class="truncate text-sm font-medium text-foreground">{{ tag.name }}</span>
                                <Badge variant="secondary" class="font-mono text-[11px]">
                                    {{ tagDeckCounts.get(tag.id) ?? tag.decks_count }}
                                </Badge>
                            </div>

                            <div v-if="confirmingDeleteTagId === tag.id" class="flex shrink-0 items-center gap-1.5">
                                <Button
                                    type="button"
                                    variant="destructive"
                                    size="xs"
                                    :disabled="deletingTagId === tag.id"
                                    @click="deleteTagById(tag.id)"
                                >
                                    <Loader2 v-if="deletingTagId === tag.id" class="animate-spin" />
                                    Confirm
                                </Button>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="xs"
                                    :disabled="deletingTagId === tag.id"
                                    @click="confirmingDeleteTagId = null"
                                >
                                    Cancel
                                </Button>
                            </div>
                            <div v-else class="flex shrink-0 items-center gap-1">
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon-xs"
                                    :aria-label="`Rename ${tag.name}`"
                                    @click="startRenamingTag(tag)"
                                >
                                    <Pencil />
                                </Button>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon-xs"
                                    class="text-muted-foreground hover:text-destructive"
                                    :aria-label="`Delete ${tag.name}`"
                                    @click="confirmingDeleteTagId = tag.id"
                                >
                                    <Trash2 />
                                </Button>
                            </div>
                        </div>
                    </li>
                </ul>
            </div>

            <DialogFooter>
                <Button type="button" variant="outline" @click="handleManageTagsDialogChange(false)">Done</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>

    <!-- Accessible Delete Confirmation Dialog -->
    <AlertDialog :open="deckToDelete !== null" @update:open="handleDeleteDialogChange">
        <AlertDialogContent>
            <AlertDialogHeader>
                <AlertDialogTitle>Delete study deck?</AlertDialogTitle>
                <AlertDialogDescription>
                    This will permanently delete
                    <strong class="text-foreground">{{ deckToDelete?.title }}</strong>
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
</template>
