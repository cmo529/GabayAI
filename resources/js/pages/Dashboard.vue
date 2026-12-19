<script setup lang="ts">
import { Deferred, Head, Link, router, useForm } from '@inertiajs/vue3';
import {
    Archive,
    ArchiveRestore,
    BookOpen,
    Check,
    CheckCircle2,
    Clock,
    FileUp,
    Folder,
    Globe,
    Images,
    Layers,
    LayoutGrid,
    Loader2,
    Lock,
    Merge,
    Pencil,
    Plus,
    Search,
    Star,
    Tag,
    Trash2,
    X,
} from '@/components/icons';
import { computed, onBeforeUnmount, ref, watch } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import DeckCard from '@/components/DeckCard.vue';
import PaginationBar from '@/components/PaginationBar.vue';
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
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useDeckGenerationMonitor } from '@/composables/useDeckGenerationMonitor';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import type { DashboardFilters, DashboardStats, DeckSummary, PaginatedData, TagSummary } from '@/types/gabay';

const props = defineProps<{
    decks: DeckSummary[];
    decks_pagination?: PaginatedData<unknown>;
    tags: TagSummary[];
    stats?: DashboardStats;
    showing_archived?: boolean;
    filters?: DashboardFilters;
}>();

const { notifyApiError, toastSuccess } = useToast();

function deckTags(deck: DeckSummary): Array<{ id: number; name: string }> {
    if (deck.tags && deck.tags.length > 0) {
        return deck.tags;
    }
    if (deck.tag_id !== null && deck.tag_name) {
        return [{ id: deck.tag_id, name: deck.tag_name }];
    }
    return [];
}

const VIEW_MODE_STORAGE_KEY = 'gabayai:dashboard-view-mode';

function resolveInitialFilter(tags: TagSummary[]): 'all' | 'untagged' | number {
    const serverTag = props.filters?.tag;
    if (serverTag === 'untagged') return 'untagged';
    if (serverTag) {
        const parsed = Number(serverTag);
        if (Number.isInteger(parsed) && parsed > 0 && tags.some((tag) => tag.id === parsed)) {
            return parsed;
        }
    }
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

function resolveInitialVisibility(): 'all' | 'private' | 'public' {
    if (props.filters?.visibility === 'private' || props.filters?.visibility === 'public') {
        return props.filters.visibility;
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
const visibilityFilter = ref<'all' | 'private' | 'public'>(resolveInitialVisibility());
const searchQuery = ref(props.filters?.q ?? '');
const viewMode = ref<'grouped' | 'grid'>(resolveInitialViewMode(props.tags.length > 0));
let searchTimer: ReturnType<typeof setTimeout> | null = null;

watch(
    () => props.filters,
    (next) => {
        if (!next) return;
        searchQuery.value = next.q;
        visibilityFilter.value =
            next.visibility === 'private' || next.visibility === 'public' ? next.visibility : 'all';
        if (next.tag === 'untagged') {
            activeFilter.value = 'untagged';
        } else if (next.tag) {
            const parsed = Number(next.tag);
            activeFilter.value = Number.isInteger(parsed) && parsed > 0 ? parsed : 'all';
        } else {
            activeFilter.value = 'all';
        }
    },
);

onBeforeUnmount(() => {
    if (searchTimer) {
        clearTimeout(searchTimer);
        searchTimer = null;
    }
});

function buildDashboardParams(overrides?: {
    archived?: boolean;
    tag?: 'all' | 'untagged' | number;
    visibility?: 'all' | 'private' | 'public';
    q?: string;
}): Record<string, string> {
    const params: Record<string, string> = {};
    const isArchived = overrides?.archived ?? Boolean(props.showing_archived);
    const nextTag = overrides?.tag ?? activeFilter.value;
    const nextVisibility = overrides?.visibility ?? visibilityFilter.value;
    const nextSearch = (overrides?.q ?? searchQuery.value).trim();

    if (isArchived) params.archived = '1';
    if (nextSearch) params.q = nextSearch;
    if (nextTag === 'untagged') params.tag = 'untagged';
    else if (typeof nextTag === 'number') params.tag = String(nextTag);
    if (nextVisibility !== 'all') params.visibility = nextVisibility;
    return params;
}

function navigateDashboardFilters(overrides?: {
    archived?: boolean;
    tag?: 'all' | 'untagged' | number;
    visibility?: 'all' | 'private' | 'public';
    q?: string;
}): void {
    if (searchTimer) {
        clearTimeout(searchTimer);
        searchTimer = null;
    }
    router.get('/dashboard', buildDashboardParams(overrides), {
        preserveState: true,
        preserveScroll: true,
        replace: true,
    });
}

function selectTagFilter(next: 'all' | 'untagged' | number): void {
    activeFilter.value = next;
    navigateDashboardFilters({ tag: next });
}

function selectVisibilityFilter(next: 'all' | 'private' | 'public'): void {
    visibilityFilter.value = next;
    navigateDashboardFilters({ visibility: next });
}

function handleSearchInput(): void {
    if (searchTimer) {
        clearTimeout(searchTimer);
    }
    searchTimer = setTimeout(() => {
        navigateDashboardFilters({ q: searchQuery.value });
    }, 250);
}

function clearDashboardFilters(): void {
    activeFilter.value = 'all';
    visibilityFilter.value = 'all';
    searchQuery.value = '';
    navigateDashboardFilters({ tag: 'all', visibility: 'all', q: '' });
}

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

const visibilityFilteredDecks = computed(() => props.decks);

const untaggedDecks = computed(() => visibilityFilteredDecks.value.filter((deck) => deckTags(deck).length === 0));

const groupedSections = computed(() => {
    const byTag = new Map<number, DeckSummary[]>();
    for (const deck of visibilityFilteredDecks.value) {
        for (const tag of deckTags(deck)) {
            const list = byTag.get(tag.id) ?? [];
            list.push(deck);
            byTag.set(tag.id, list);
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
    if (activeFilter.value === 'all') return visibilityFilteredDecks.value;
    if (activeFilter.value === 'untagged') return untaggedDecks.value;
    return visibilityFilteredDecks.value.filter((deck) => deckTags(deck).some((tag) => tag.id === activeFilter.value));
});

const showGroupedView = computed(
    () =>
        activeFilter.value === 'all' &&
        viewMode.value === 'grouped' &&
        availableTags.value.length > 0 &&
        visibilityFilteredDecks.value.length > 0,
);

const activeTagName = computed(() => {
    if (typeof activeFilter.value !== 'number') return null;
    return availableTags.value.find((tag) => tag.id === activeFilter.value)?.name ?? null;
});

const createDeckHref = computed(() =>
    typeof activeFilter.value === 'number' ? `/decks/create?tag=${activeFilter.value}` : '/decks/create',
);

const studyDueHref = computed(() =>
    typeof activeFilter.value === 'number' ? `/study/due?tag=${activeFilter.value}` : '/study/due',
);

const studyStarredHref = computed(() =>
    typeof activeFilter.value === 'number'
        ? `/study/due?mode=starred&tag=${activeFilter.value}`
        : '/study/due?mode=starred',
);

let isReconciling = false;

function reconcileDecks(): void {
    if (isReconciling) return;
    isReconciling = true;
    router.reload({
        only: ['decks', 'decks_pagination', 'tags', 'stats'],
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
    tag_ids: number[];
    is_public: boolean;
}>({
    title: '',
    description: '',
    tag_ids: [],
    is_public: false,
});

const mergeDialogOpen = ref(false);
const mergeForm = useForm<{
    title: string;
    description: string;
    deck_ids: number[];
    delete_originals: boolean;
}>({
    title: '',
    description: '',
    deck_ids: [],
    delete_originals: false,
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
    editForm.tag_ids = deckTags(deck).map((tag) => tag.id);
    editForm.is_public = deck.is_public;
}

function toggleDeckVisibility(deck: DeckSummary): void {
    router.patch(
        `/decks/${deck.id}/visibility`,
        { is_public: !deck.is_public },
        {
            preserveScroll: true,
        },
    );
}

function toggleDeckArchive(deck: DeckSummary): void {
    if (deck.archived_at) {
        router.delete(`/decks/${deck.id}/archive`, { preserveScroll: true });
    } else {
        router.post(`/decks/${deck.id}/archive`, {}, { preserveScroll: true });
    }
}

async function toggleDeckBookmark(deck: DeckSummary): Promise<void> {
    const method = deck.is_bookmarked ? 'DELETE' : 'POST';
    try {
        const response = await fetch(`/decks/${deck.id}/bookmark`, {
            method,
            headers: {
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
        });
        if (!response.ok) {
            const msg = await extractResponseErrorMessage(response, 'Could not update bookmark.');
            notifyApiError(msg, { fallbackTitle: 'Bookmark error' });
            return;
        }
        router.reload({ only: ['decks'], preserveErrors: true });
    } catch (err) {
        notifyApiError(parseUnknownErrorMessage(err, 'Could not update bookmark.'), {
            fallbackTitle: 'Bookmark error',
        });
    }
}

function openMergeDialog(): void {
    mergeForm.clearErrors();
    mergeForm.reset();
    mergeDialogOpen.value = true;
}

function toggleMergeDeck(deckId: number): void {
    if (mergeForm.deck_ids.includes(deckId)) {
        mergeForm.deck_ids = mergeForm.deck_ids.filter((id) => id !== deckId);
    } else {
        mergeForm.deck_ids = [...mergeForm.deck_ids, deckId];
    }
    mergeForm.clearErrors('deck_ids');
}

function submitMerge(): void {
    mergeForm.post('/decks/merge', {
        onSuccess: () => {
            mergeDialogOpen.value = false;
            mergeForm.reset();
        },
    });
}

function switchArchiveView(archived: boolean): void {
    activeFilter.value = 'all';
    visibilityFilter.value = 'all';
    searchQuery.value = '';
    navigateDashboardFilters({ archived, tag: 'all', visibility: 'all', q: '' });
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
                Spaced-repetition flashcards and adaptive quizzes powered by AI.
            </p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
            <Button v-if="(stats?.total_due_cards ?? 0) > 0 && !props.showing_archived" as-child size="sm">
                <Link :href="studyDueHref" prefetch>
                    <BookOpen />
                    Study All Due
                    <Badge variant="secondary" class="ml-0.5 font-mono text-[10px]">
                        {{ stats?.total_due_cards }}
                    </Badge>
                </Link>
            </Button>
            <Button v-if="!props.showing_archived && props.decks.length > 0" as-child variant="outline" size="sm">
                <Link :href="studyStarredHref" prefetch>
                    <Star />
                    Starred
                </Link>
            </Button>
            <Button
                v-if="props.decks.length >= 2 && !props.showing_archived"
                type="button"
                variant="outline"
                size="sm"
                @click="openMergeDialog"
            >
                <Merge />
                Merge Decks
            </Button>
            <Button as-child variant="outline" size="sm">
                <Link href="/community" prefetch>
                    <Globe />
                    Public Library
                    <Badge
                        v-if="(stats?.public_decks_count ?? 0) > 0"
                        variant="secondary"
                        class="ml-0.5 font-mono text-[10px]"
                    >
                        {{ stats?.public_decks_count }}
                    </Badge>
                </Link>
            </Button>
            <Button as-child variant="outline" size="sm">
                <Link href="/decks/create?mode=photos">
                    <Images />
                    From Photos
                </Link>
            </Button>
            <Button as-child variant="outline" size="sm">
                <Link href="/decks/create?mode=import">
                    <FileUp />
                    Import Cards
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
        v-if="
            decks.length > 0 ||
            availableTags.length > 0 ||
            searchQuery ||
            activeFilter !== 'all' ||
            visibilityFilter !== 'all'
        "
        class="mt-5 flex flex-col gap-3"
    >
        <div class="flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between">
            <div class="relative w-full sm:max-w-sm">
                <Search
                    class="pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2 text-muted-foreground"
                />
                <Input
                    v-model="searchQuery"
                    type="search"
                    placeholder="Search your decks by title, notes, or tag…"
                    class="h-8 pr-8 pl-8 text-xs"
                    aria-label="Search your decks"
                    @input="handleSearchInput"
                />
                <button
                    v-if="searchQuery"
                    type="button"
                    aria-label="Clear deck search"
                    class="absolute top-1/2 right-2 -translate-y-1/2 rounded p-0.5 text-muted-foreground hover:text-foreground"
                    @click="
                        searchQuery = '';
                        navigateDashboardFilters({ q: '' });
                    "
                >
                    <X class="size-3.5" />
                </button>
            </div>
        </div>

        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="Filter decks by tag">
                <Button
                    type="button"
                    size="xs"
                    :variant="activeFilter === 'all' ? 'default' : 'outline'"
                    @click="selectTagFilter('all')"
                >
                    All
                    <span class="font-mono text-[11px] opacity-80">{{
                        props.showing_archived
                            ? (stats?.archived_decks_count ?? visibilityFilteredDecks.length)
                            : (stats?.total_decks ?? visibilityFilteredDecks.length)
                    }}</span>
                </Button>

                <Button
                    v-for="tag in sortedTags"
                    :key="tag.id"
                    type="button"
                    size="xs"
                    :variant="activeFilter === tag.id ? 'default' : 'outline'"
                    @click="selectTagFilter(tag.id)"
                >
                    <Tag />
                    <span class="max-w-36 truncate">{{ tag.name }}</span>
                    <span class="font-mono text-[11px] opacity-80">{{ tag.decks_count }}</span>
                </Button>

                <Button
                    type="button"
                    size="xs"
                    :variant="activeFilter === 'untagged' ? 'default' : 'outline'"
                    @click="selectTagFilter('untagged')"
                >
                    Untagged
                </Button>
            </div>

            <div class="flex shrink-0 flex-wrap items-center gap-2">
                <div
                    v-if="(stats?.archived_decks_count ?? 0) > 0 || props.showing_archived"
                    class="inline-flex items-center rounded-md border border-border bg-card p-0.5 shadow-2xs"
                    role="group"
                    aria-label="Filter active or archived decks"
                >
                    <Button
                        type="button"
                        size="xs"
                        :variant="!props.showing_archived ? 'secondary' : 'ghost'"
                        @click="switchArchiveView(false)"
                    >
                        <Layers />
                        Active
                    </Button>
                    <Button
                        type="button"
                        size="xs"
                        :variant="props.showing_archived ? 'secondary' : 'ghost'"
                        @click="switchArchiveView(true)"
                    >
                        <Archive />
                        Archived
                        <span v-if="(stats?.archived_decks_count ?? 0) > 0" class="font-mono text-[11px] opacity-75">
                            {{ stats?.archived_decks_count }}
                        </span>
                    </Button>
                </div>

                <div
                    v-if="decks.length > 0 || visibilityFilter !== 'all'"
                    class="inline-flex items-center rounded-md border border-border bg-card p-0.5 shadow-2xs"
                    role="group"
                    aria-label="Filter by deck visibility"
                >
                    <Button
                        type="button"
                        size="xs"
                        :variant="visibilityFilter === 'all' ? 'secondary' : 'ghost'"
                        @click="selectVisibilityFilter('all')"
                    >
                        All
                    </Button>
                    <Button
                        type="button"
                        size="xs"
                        :variant="visibilityFilter === 'private' ? 'secondary' : 'ghost'"
                        @click="selectVisibilityFilter('private')"
                    >
                        <Lock />
                        Private
                    </Button>
                    <Button
                        type="button"
                        size="xs"
                        :variant="visibilityFilter === 'public' ? 'secondary' : 'ghost'"
                        @click="selectVisibilityFilter('public')"
                    >
                        <Globe />
                        Public
                    </Button>
                </div>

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
        </div>
    </section>

    <!-- Empty State -->
    <Card
        v-if="decks.length === 0 && !searchQuery && activeFilter === 'all' && visibilityFilter === 'all'"
        class="la-trigger mt-6 border-2 border-dashed py-12 text-center shadow-none"
    >
        <CardHeader class="flex flex-col items-center gap-3 text-center">
            <BrandMark size="lg" :show-wordmark="false" />
            <CardTitle class="text-lg">
                {{ props.showing_archived ? 'No archived decks' : 'No study decks yet' }}
            </CardTitle>
            <CardDescription class="max-w-md text-balance">
                {{
                    props.showing_archived
                        ? 'Archived decks are tucked away from your active workspace and due queues. You can restore any archived deck anytime.'
                        : 'Upload a PDF, DOCX, PPT/PPTX, add photos of your notes, or paste lecture notes and GabayAI will generate spaced-repetition flashcards and quizzes.'
                }}
            </CardDescription>
        </CardHeader>
        <CardFooter class="flex-wrap justify-center gap-2.5">
            <Button v-if="props.showing_archived" type="button" variant="outline" @click="switchArchiveView(false)">
                <ArchiveRestore />
                Back to Active Decks
            </Button>
            <template v-else>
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
            </template>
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
                    @select-tag="selectTagFilter"
                    @toggle-visibility="toggleDeckVisibility"
                    @toggle-archive="toggleDeckArchive"
                    @toggle-bookmark="toggleDeckBookmark"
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
                    @select-tag="selectTagFilter"
                    @toggle-visibility="toggleDeckVisibility"
                    @toggle-archive="toggleDeckArchive"
                    @toggle-bookmark="toggleDeckBookmark"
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
            <Button type="button" variant="outline" size="sm" @click="clearDashboardFilters"> Show All Decks </Button>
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
            @select-tag="selectTagFilter"
            @toggle-visibility="toggleDeckVisibility"
            @toggle-archive="toggleDeckArchive"
            @toggle-bookmark="toggleDeckBookmark"
        />
    </section>

    <PaginationBar
        v-if="decks_pagination && decks_pagination.last_page > 1"
        :pagination="decks_pagination"
        noun="decks"
        class="mt-6 rounded-xl border border-border bg-card shadow-xs"
    />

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
                        Tags / Classifications <span class="font-normal text-muted-foreground">(optional)</span>
                    </Label>
                    <TagCombobox
                        id="edit-deck-tag"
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

                <div
                    class="flex items-center justify-between gap-4 rounded-lg border border-border bg-muted/25 px-3.5 py-2.5"
                >
                    <div class="flex min-w-0 items-start gap-2.5">
                        <Globe v-if="editForm.is_public" class="mt-0.5 size-4 shrink-0 text-primary" />
                        <Lock v-else class="mt-0.5 size-4 shrink-0 text-muted-foreground" />
                        <div class="min-w-0">
                            <Label for="edit-deck-visibility" class="cursor-pointer text-xs font-semibold">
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
                        id="edit-deck-visibility"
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

    <!-- Merge Decks Dialog -->
    <Dialog :open="mergeDialogOpen" @update:open="mergeDialogOpen = $event">
        <DialogContent class="sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Merge study decks</DialogTitle>
                <DialogDescription>
                    Combine two or more decks into a single new deck with all flashcards, quiz questions, and tags.
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submitMerge">
                <div class="flex flex-col gap-1.5">
                    <Label for="merge-deck-title">Merged Deck Title</Label>
                    <Input
                        id="merge-deck-title"
                        v-model="mergeForm.title"
                        type="text"
                        required
                        maxlength="160"
                        placeholder="e.g., Midterm Comprehensive Review"
                        :aria-invalid="Boolean(mergeForm.errors.title)"
                    />
                    <p v-if="mergeForm.errors.title" class="text-xs text-destructive">
                        {{ mergeForm.errors.title }}
                    </p>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label for="merge-deck-description">
                        Description <span class="font-normal text-muted-foreground">(optional)</span>
                    </Label>
                    <Input
                        id="merge-deck-description"
                        v-model="mergeForm.description"
                        type="text"
                        maxlength="1000"
                        placeholder="Combined from selected modules"
                    />
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label>Select Decks ({{ mergeForm.deck_ids.length }} selected)</Label>
                    <div class="max-h-52 divide-y divide-border overflow-y-auto rounded-lg border border-border">
                        <label
                            v-for="deck in props.decks"
                            :key="deck.id"
                            class="flex cursor-pointer items-center justify-between gap-3 px-3 py-2 text-xs hover:bg-muted/40"
                        >
                            <span class="flex min-w-0 items-center gap-2.5">
                                <input
                                    type="checkbox"
                                    :checked="mergeForm.deck_ids.includes(deck.id)"
                                    class="size-4 shrink-0 rounded border border-border accent-primary"
                                    @change="toggleMergeDeck(deck.id)"
                                />
                                <span class="truncate font-medium text-foreground">{{ deck.title }}</span>
                            </span>
                            <span class="shrink-0 font-mono text-[11px] text-muted-foreground">
                                {{ deck.total_cards }}c · {{ deck.quiz_count }}q
                            </span>
                        </label>
                    </div>
                    <p v-if="mergeForm.errors.deck_ids" class="text-xs text-destructive">
                        {{ mergeForm.errors.deck_ids }}
                    </p>
                </div>

                <div
                    class="flex items-center justify-between gap-4 rounded-lg border border-border bg-muted/25 px-3.5 py-2.5"
                >
                    <div class="min-w-0">
                        <Label for="merge-delete-originals" class="cursor-pointer text-xs font-semibold">
                            Delete original decks after merging
                        </Label>
                        <p class="text-[11px] text-muted-foreground">Leave off to keep your original decks intact.</p>
                    </div>
                    <Switch
                        id="merge-delete-originals"
                        :model-value="mergeForm.delete_originals"
                        @update:model-value="mergeForm.delete_originals = Boolean($event)"
                    />
                </div>

                <DialogFooter>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="mergeForm.processing"
                        @click="mergeDialogOpen = false"
                    >
                        Cancel
                    </Button>
                    <Button type="submit" :disabled="mergeForm.processing || mergeForm.deck_ids.length < 2">
                        <Loader2 v-if="mergeForm.processing" class="animate-spin" />
                        {{ mergeForm.processing ? 'Merging…' : 'Create Merged Deck' }}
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
                                    {{ tag.decks_count }}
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
