<script setup lang="ts">
import { Head, Link, router } from '@inertiajs/vue3';
import { Bookmark, Globe, Loader2, Plus, Search, Tag, User, X } from '@/components/icons';
import { computed, ref, watch } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import DeckCard from '@/components/DeckCard.vue';
import PaginationBar from '@/components/PaginationBar.vue';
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
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import type { DeckSummary, PaginatedData, PublicTagSummary } from '@/types/gabay';

const props = defineProps<{
    decks: PaginatedData<DeckSummary>;
    total_public_decks: number;
    scoped_public_decks: number;
    saved_public_decks_count: number;
    tags: PublicTagSummary[];
    filters: {
        q: string;
        tag: string;
        sort: string;
        mine: boolean;
        saved: boolean;
    };
}>();

const { notifyApiError } = useToast();

const search = ref(props.filters.q);
const selectedTag = ref(props.filters.tag);
const sort = ref(props.filters.sort || 'newest');
const mineOnly = ref(props.filters.mine);
const savedOnly = ref(props.filters.saved);

const deckToDelete = ref<DeckSummary | null>(null);
const deletingDeck = ref(false);

const hasActiveFilters = computed(() =>
    Boolean(
        props.filters.q ||
        props.filters.tag ||
        props.filters.mine ||
        props.filters.saved ||
        props.filters.sort !== 'newest',
    ),
);
const hasResettableFilters = computed(() =>
    Boolean(props.filters.q || props.filters.tag || props.filters.mine || props.filters.saved),
);
const hasSelectedTagInList = computed(() => props.tags.some((t) => t.normalized_name === selectedTag.value));

function normalizeTagFilter(raw: string): string {
    return raw.trim().replace(/\s+/g, ' ').toLowerCase();
}

watch(
    () => props.filters,
    (next) => {
        search.value = next.q;
        selectedTag.value = next.tag;
        sort.value = next.sort || 'newest';
        mineOnly.value = next.mine;
        savedOnly.value = next.saved;
    },
);

function applyFilters(): void {
    const query: Record<string, string> = {};
    if (search.value.trim()) {
        query.q = search.value.trim();
    }
    if (selectedTag.value) {
        query.tag = selectedTag.value;
    }
    if (sort.value && sort.value !== 'newest') {
        query.sort = sort.value;
    }
    if (mineOnly.value) {
        query.mine = '1';
    }
    if (savedOnly.value) {
        query.saved = '1';
    }

    router.get('/community', query, {
        preserveState: true,
        preserveScroll: true,
        replace: true,
    });
}

function handleSortChange(value: unknown): void {
    sort.value = String(value || 'newest');
    applyFilters();
}

function setScopeFilter(scope: 'all' | 'mine' | 'saved'): void {
    mineOnly.value = scope === 'mine';
    savedOnly.value = scope === 'saved';
    applyFilters();
}

function setTagFilter(normalizedTag: string): void {
    selectedTag.value = normalizedTag;
    applyFilters();
}

function toggleTagFilter(normalizedTag: string): void {
    selectedTag.value = selectedTag.value === normalizedTag ? '' : normalizedTag;
    applyFilters();
}

function handleSelectCardTag(_tagId: number, tagName: string): void {
    const normalized = normalizeTagFilter(tagName);
    if (!normalized || selectedTag.value === normalized) return;
    selectedTag.value = normalized;
    applyFilters();
}

function clearFilters(): void {
    search.value = '';
    selectedTag.value = '';
    sort.value = 'newest';
    mineOnly.value = false;
    savedOnly.value = false;
    applyFilters();
}

async function toggleBookmark(deck: DeckSummary): Promise<void> {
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
        router.reload({
            only: ['decks', 'saved_public_decks_count', 'scoped_public_decks', 'tags'],
        });
    } catch (err) {
        notifyApiError(parseUnknownErrorMessage(err, 'Could not update bookmark.'), {
            fallbackTitle: 'Bookmark error',
        });
    }
}

function toggleDeckArchive(deck: DeckSummary): void {
    if (deck.archived_at) {
        router.delete(`/decks/${deck.id}/archive`, { preserveScroll: true });
    } else {
        router.post(`/decks/${deck.id}/archive`, {}, { preserveScroll: true });
    }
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

function cloneDeck(deck: DeckSummary): void {
    router.post(`/decks/${deck.id}/clones`);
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
</script>

<template>
    <Head title="Public Library" />
    <div class="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
            <div class="flex items-center gap-2">
                <h1 class="text-2xl font-bold tracking-tight text-foreground">Public Library</h1>
                <Badge variant="info" class="font-mono text-xs">
                    <Globe class="size-3" />
                    {{ props.total_public_decks }}
                </Badge>
            </div>
            <p class="mt-0.5 text-sm text-muted-foreground">
                Study, quiz, export, or save a private copy of public decks shared by the community.
            </p>
        </div>
        <Button as-child size="sm">
            <Link href="/decks/create">
                <Plus />
                Create &amp; Share Deck
            </Link>
        </Button>
    </div>

    <section class="mt-5 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <form class="flex flex-1 items-center gap-2 sm:max-w-md" @submit.prevent="applyFilters">
            <div class="relative flex-1">
                <Search
                    class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
                />
                <Input
                    v-model="search"
                    type="search"
                    placeholder="Search public decks by title, topic, or tag…"
                    class="pl-9"
                    aria-label="Search public decks"
                />
            </div>
            <Button type="submit" variant="outline" size="sm">Search</Button>
            <Button
                v-if="hasActiveFilters"
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label="Clear filters"
                @click="clearFilters"
            >
                <X />
            </Button>
        </form>

        <div class="flex flex-wrap items-center gap-2">
            <div
                class="inline-flex items-center rounded-md border border-border bg-card p-0.5 shadow-2xs"
                role="group"
                aria-label="Filter public decks"
            >
                <Button
                    type="button"
                    size="xs"
                    :variant="!mineOnly && !savedOnly ? 'secondary' : 'ghost'"
                    @click="setScopeFilter('all')"
                >
                    <Globe />
                    All Public
                </Button>
                <Button
                    type="button"
                    size="xs"
                    :variant="mineOnly ? 'secondary' : 'ghost'"
                    @click="setScopeFilter('mine')"
                >
                    <User />
                    My Public
                </Button>
                <Button
                    type="button"
                    size="xs"
                    :variant="savedOnly ? 'secondary' : 'ghost'"
                    @click="setScopeFilter('saved')"
                >
                    <Bookmark />
                    Saved
                    <span v-if="props.saved_public_decks_count > 0" class="font-mono text-[11px] opacity-75">
                        {{ props.saved_public_decks_count }}
                    </span>
                </Button>
            </div>

            <Select :model-value="sort" @update:model-value="handleSortChange">
                <SelectTrigger class="h-8 w-36 text-xs" aria-label="Sort public decks">
                    <SelectValue placeholder="Sort by" />
                </SelectTrigger>
                <SelectContent>
                    <SelectGroup>
                        <SelectItem value="newest">Newest</SelectItem>
                        <SelectItem value="cards">Most items</SelectItem>
                        <SelectItem value="title">Title (A–Z)</SelectItem>
                    </SelectGroup>
                </SelectContent>
            </Select>
        </div>
    </section>

    <section
        v-if="props.tags.length > 0 || props.filters.tag"
        class="mt-3 flex flex-wrap items-center gap-1.5"
        role="group"
        aria-label="Filter public decks by tag"
    >
        <Button type="button" size="xs" :variant="!selectedTag ? 'default' : 'outline'" @click="setTagFilter('')">
            All
            <span class="font-mono text-[11px] opacity-80">{{ props.scoped_public_decks }}</span>
        </Button>

        <Button
            v-for="tag in props.tags"
            :key="tag.normalized_name"
            type="button"
            size="xs"
            :variant="selectedTag === tag.normalized_name ? 'default' : 'outline'"
            @click="toggleTagFilter(tag.normalized_name)"
        >
            <Tag />
            <span class="max-w-36 truncate">{{ tag.name }}</span>
            <span class="font-mono text-[11px] opacity-80">{{ tag.decks_count }}</span>
        </Button>

        <Button
            v-if="selectedTag && !hasSelectedTagInList"
            type="button"
            size="xs"
            variant="default"
            @click="setTagFilter('')"
        >
            <Tag />
            <span class="max-w-36 truncate">{{ selectedTag }}</span>
            <X class="size-3" />
        </Button>
    </section>

    <Card v-if="decks.data.length === 0" class="mt-6 border-2 border-dashed py-12 text-center shadow-none">
        <CardHeader class="flex flex-col items-center gap-3 text-center">
            <BrandMark size="lg" :show-wordmark="false" />
            <CardTitle class="text-lg">
                {{
                    props.total_public_decks === 0 ? 'No public decks shared yet' : 'No public decks match your filters'
                }}
            </CardTitle>
            <CardDescription class="max-w-md text-balance">
                {{
                    props.total_public_decks === 0
                        ? 'Decks are Private by default. Toggle a deck to Public when creating or editing it to share it with everyone here.'
                        : 'Try clearing your search or switching back to all public decks.'
                }}
            </CardDescription>
        </CardHeader>
        <CardFooter class="justify-center gap-2">
            <Button v-if="hasResettableFilters" type="button" variant="outline" @click="clearFilters">
                Reset Filters
            </Button>
            <Button as-child>
                <Link href="/decks/create">
                    <Plus />
                    Create a Deck
                </Link>
            </Button>
        </CardFooter>
    </Card>

    <template v-else>
        <section class="mt-6 grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
            <DeckCard
                v-for="deck in decks.data"
                :key="deck.id"
                :deck="deck"
                :show-tag-badge="true"
                :show-author="true"
                @edit="router.visit(`/decks/${deck.id}`)"
                @delete="deckToDelete = $event"
                @select-tag="handleSelectCardTag"
                @toggle-visibility="toggleDeckVisibility"
                @toggle-archive="toggleDeckArchive"
                @toggle-bookmark="toggleBookmark"
                @clone="cloneDeck"
            />
        </section>

        <Card v-if="decks.last_page > 1" class="mt-5 overflow-hidden py-0 shadow-xs">
            <PaginationBar :pagination="decks" noun="decks" />
        </Card>
    </template>

    <AlertDialog :open="deckToDelete !== null" @update:open="handleDeleteDialogChange">
        <AlertDialogContent>
            <AlertDialogHeader>
                <AlertDialogTitle>Delete public deck?</AlertDialogTitle>
                <AlertDialogDescription>
                    This will permanently delete
                    <strong class="text-foreground">{{ deckToDelete?.title }}</strong>
                    from everyone's Public Library along with its flashcards and quiz questions.
                    <span v-if="deckToDelete && !deckToDelete.is_owner" class="mt-2 block text-xs text-warning">
                        Admin moderation: uploaded by {{ deckToDelete.author_name }}.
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
</template>
