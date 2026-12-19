<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import {
    Archive,
    ArchiveRestore,
    BookOpen,
    Bookmark,
    Copy,
    Download,
    Ellipsis,
    Eye,
    Globe,
    HelpCircle,
    Lock,
    Pencil,
    Tag,
    Trash2,
    User,
} from '@/components/icons';
import { computed } from 'vue';

import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuGroup,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Progress } from '@/components/ui/progress';
import type { DeckGenerationNotice, DeckSummary } from '@/types/gabay';

const props = withDefaults(
    defineProps<{
        deck: DeckSummary;
        showTagBadge?: boolean;
        showAuthor?: boolean;
        slow?: boolean;
        activeNotice?: DeckGenerationNotice;
    }>(),
    {
        showTagBadge: true,
        showAuthor: false,
        slow: false,
        activeNotice: undefined,
    },
);

const emit = defineEmits<{
    edit: [deck: DeckSummary];
    delete: [deck: DeckSummary];
    selectTag: [tagId: number, tagName: string];
    toggleVisibility: [deck: DeckSummary];
    toggleArchive: [deck: DeckSummary];
    toggleBookmark: [deck: DeckSummary];
    clone: [deck: DeckSummary];
}>();

const resolvedTags = computed(() => {
    if (props.deck.tags && props.deck.tags.length > 0) {
        return props.deck.tags;
    }
    if (props.deck.tag_id !== null && props.deck.tag_name) {
        return [{ id: props.deck.tag_id, name: props.deck.tag_name }];
    }
    return [];
});
const visibleTags = computed(() => resolvedTags.value.slice(0, 3));
const overflowTagCount = computed(() => Math.max(0, resolvedTags.value.length - 3));

const DECK_ACCENT_BARS = ['bg-deck-1', 'bg-deck-2', 'bg-deck-3', 'bg-deck-4'] as const;

function progressPercent(deck: DeckSummary): number {
    if (deck.status === 'ready') return 100;
    if (deck.total_chunks <= 0) return deck.status === 'processing' ? 12 : 4;
    return Math.min(100, Math.round((deck.completed_chunks / deck.total_chunks) * 100));
}

function statusBadgeVariant(status: DeckSummary['status']): 'success' | 'tint' | 'warning' | 'destructive' {
    switch (status) {
        case 'ready':
            return 'success';
        case 'processing':
            return 'tint';
        case 'pending':
            return 'warning';
        case 'failed':
            return 'destructive';
    }
}

function deckAccentBarClass(deck: DeckSummary): string {
    if (deck.status === 'failed') return 'bg-destructive';
    if (deck.status === 'pending' || deck.status === 'processing') return 'bg-warning';
    return DECK_ACCENT_BARS[Math.abs(deck.id) % DECK_ACCENT_BARS.length];
}
</script>

<template>
    <Card
        class="flex flex-col justify-between gap-4 overflow-hidden pt-0 pb-4 shadow-xs transition-all duration-200 hover:-translate-y-0.5 hover:border-accent-border hover:shadow-md"
    >
        <div>
            <div class="h-1 w-full" :class="deckAccentBarClass(props.deck)" aria-hidden="true" />
            <CardHeader class="gap-1.5 px-5 pt-4 pb-0">
                <div class="flex items-start justify-between gap-2.5">
                    <CardTitle class="line-clamp-2 min-w-0 text-base leading-snug break-words">
                        <Link :href="`/decks/${props.deck.id}`" prefetch class="transition-colors hover:text-primary">
                            {{ props.deck.title }}
                        </Link>
                    </CardTitle>
                    <div class="flex shrink-0 items-center gap-1.5">
                        <Badge v-if="props.deck.archived_at" variant="secondary" class="text-[11px]">
                            <Archive class="size-3 text-muted-foreground" />
                            Archived
                        </Badge>
                        <Badge
                            :variant="props.deck.is_public ? 'info' : 'outline'"
                            class="text-[11px]"
                            :title="
                                props.deck.is_public ? 'Public: visible to all users' : 'Private: visible only to you'
                            "
                        >
                            <Globe v-if="props.deck.is_public" class="size-3" />
                            <Lock v-else class="size-3 text-muted-foreground" />
                            {{ props.deck.is_public ? 'Public' : 'Private' }}
                        </Badge>
                        <Badge :variant="statusBadgeVariant(props.deck.status)" class="capitalize">
                            <span
                                v-if="props.deck.status === 'processing'"
                                class="size-1.5 animate-pulse rounded-full bg-current"
                                aria-hidden="true"
                            />
                            {{ props.deck.status }}
                        </Badge>
                    </div>
                </div>
                <CardDescription v-if="props.deck.description" class="line-clamp-2 text-xs">
                    {{ props.deck.description }}
                </CardDescription>
            </CardHeader>
        </div>

        <CardContent class="flex flex-col gap-3 px-5">
            <div
                v-if="props.showAuthor || !props.deck.is_owner"
                class="flex flex-wrap items-center justify-end gap-2 text-[11px] text-muted-foreground"
            >
                <span class="inline-flex items-center gap-1 truncate">
                    <User class="size-3 shrink-0" />
                    <span class="truncate">
                        {{ props.deck.is_owner ? 'You' : props.deck.author_name }}
                    </span>
                </span>
            </div>

            <div
                v-if="props.deck.status === 'pending' || props.deck.status === 'processing'"
                class="flex flex-col gap-1.5"
            >
                <div class="flex items-center justify-between text-xs font-medium text-foreground">
                    <span>Generating study material…</span>
                    <span class="font-mono text-muted-foreground">
                        {{ props.deck.completed_chunks }} / {{ props.deck.total_chunks || '…' }}
                    </span>
                </div>
                <Progress :model-value="progressPercent(props.deck)" class="h-1.5" />
                <p v-if="props.activeNotice" class="text-[11px] font-medium text-warning">
                    {{ props.activeNotice.title }}{{ props.activeNotice.retrying ? ' — retrying automatically…' : '' }}
                </p>
                <p v-else-if="props.slow" class="text-[11px] font-medium text-warning">
                    {{
                        props.deck.status === 'pending'
                            ? 'Waiting in queue longer than usual…'
                            : 'Taking longer than usual (high demand or large material)…'
                    }}
                </p>
            </div>

            <Alert v-else-if="props.deck.status === 'failed'" variant="destructive" class="px-3 py-2 text-xs">
                <AlertDescription>
                    {{ props.deck.error_message ?? 'Generation failed. Open deck to retry.' }}
                </AlertDescription>
            </Alert>

            <div
                v-if="
                    (props.showTagBadge && visibleTags.length > 0) ||
                    props.deck.total_cards > 0 ||
                    props.deck.due_cards > 0 ||
                    props.deck.quiz_count > 0
                "
                class="flex flex-wrap items-center gap-1.5"
            >
                <template v-if="props.showTagBadge && visibleTags.length > 0">
                    <Badge v-for="tag in visibleTags" :key="tag.id" as-child variant="outline" class="text-[11px]">
                        <button
                            type="button"
                            class="cursor-pointer hover:border-accent-border hover:bg-accent-tint/60"
                            @click="emit('selectTag', tag.id, tag.name)"
                        >
                            <Tag class="size-3 text-muted-foreground" />
                            <span class="max-w-36 truncate">{{ tag.name }}</span>
                        </button>
                    </Badge>
                    <Badge v-if="overflowTagCount > 0" variant="outline" class="font-mono text-[11px]">
                        +{{ overflowTagCount }}
                    </Badge>
                </template>
                <Badge v-if="props.deck.total_cards > 0" variant="secondary" class="font-mono text-[11px]">
                    {{ props.deck.total_cards }} {{ props.deck.total_cards === 1 ? 'Card' : 'Cards' }}
                </Badge>
                <Badge v-if="props.deck.due_cards > 0" variant="tint" class="font-mono text-[11px]">
                    {{ props.deck.due_cards }} Due
                </Badge>
                <Badge v-if="props.deck.quiz_count > 0" variant="info" class="font-mono text-[11px]">
                    {{ props.deck.quiz_count }} {{ props.deck.quiz_count === 1 ? 'Question' : 'Questions' }}
                </Badge>
            </div>
        </CardContent>

        <CardFooter class="flex items-center justify-between gap-2 border-t border-border/80 px-4 pt-3 sm:px-5">
            <div class="flex min-w-0 flex-wrap items-center gap-1.5">
                <Button v-if="props.deck.total_cards > 0" as-child size="xs">
                    <Link
                        :href="
                            props.deck.due_cards > 0
                                ? `/decks/${props.deck.id}/study`
                                : `/decks/${props.deck.id}/study?all=true`
                        "
                        prefetch
                    >
                        <BookOpen />
                        {{ props.deck.due_cards > 0 ? `Study (${props.deck.due_cards})` : 'Practice' }}
                    </Link>
                </Button>
                <Button v-if="props.deck.quiz_count > 0" as-child variant="outline" size="xs">
                    <Link :href="`/decks/${props.deck.id}/quiz`" prefetch>
                        <HelpCircle />
                        Quiz ({{ props.deck.quiz_count }})
                    </Link>
                </Button>
                <Button
                    v-if="props.deck.total_cards === 0 && props.deck.quiz_count === 0"
                    as-child
                    variant="outline"
                    size="xs"
                >
                    <Link :href="`/decks/${props.deck.id}`" prefetch>
                        <Eye />
                        Open Deck
                    </Link>
                </Button>
            </div>

            <div class="flex shrink-0 items-center gap-1">
                <Button
                    v-if="props.deck.is_public"
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    class="size-8 shrink-0 sm:size-6"
                    :class="
                        props.deck.is_bookmarked
                            ? 'text-primary hover:text-primary/80'
                            : 'text-muted-foreground hover:text-foreground'
                    "
                    :aria-label="props.deck.is_bookmarked ? 'Remove bookmark' : 'Bookmark public deck'"
                    :title="props.deck.is_bookmarked ? 'Saved in bookmarks' : 'Save bookmark'"
                    @click="emit('toggleBookmark', props.deck)"
                >
                    <Bookmark :class="props.deck.is_bookmarked ? 'fill-current' : ''" />
                </Button>

                <DropdownMenu>
                    <DropdownMenuTrigger as-child>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            class="size-8 shrink-0 text-muted-foreground hover:text-foreground sm:size-6"
                            :aria-label="`Actions for ${props.deck.title}`"
                        >
                            <Ellipsis />
                        </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end" class="w-48">
                        <DropdownMenuGroup>
                            <DropdownMenuItem as-child>
                                <Link :href="`/decks/${props.deck.id}`" prefetch>
                                    <Eye />
                                    Inspect Deck
                                </Link>
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                v-if="!props.deck.is_owner && props.deck.is_public"
                                @select="emit('clone', props.deck)"
                            >
                                <Copy />
                                Copy to My Decks
                            </DropdownMenuItem>
                            <DropdownMenuItem v-if="props.deck.total_cards > 0 || props.deck.quiz_count > 0" as-child>
                                <a :href="`/decks/${props.deck.id}/cards/export`" download>
                                    <Download />
                                    Export JSON
                                </a>
                            </DropdownMenuItem>
                        </DropdownMenuGroup>

                        <template v-if="props.deck.can_edit || props.deck.can_delete">
                            <DropdownMenuSeparator />

                            <DropdownMenuGroup>
                                <DropdownMenuItem
                                    v-if="props.deck.can_edit"
                                    @select="emit('toggleVisibility', props.deck)"
                                >
                                    <Lock v-if="props.deck.is_public" />
                                    <Globe v-else />
                                    {{ props.deck.is_public ? 'Make Private' : 'Make Public' }}
                                </DropdownMenuItem>
                                <DropdownMenuItem v-if="props.deck.can_edit" @select="emit('edit', props.deck)">
                                    <Pencil />
                                    Edit Deck
                                </DropdownMenuItem>
                                <DropdownMenuItem
                                    v-if="props.deck.can_edit"
                                    @select="emit('toggleArchive', props.deck)"
                                >
                                    <ArchiveRestore v-if="props.deck.archived_at" />
                                    <Archive v-else />
                                    {{ props.deck.archived_at ? 'Restore Deck' : 'Archive Deck' }}
                                </DropdownMenuItem>
                                <DropdownMenuItem
                                    v-if="props.deck.can_delete"
                                    variant="destructive"
                                    @select="emit('delete', props.deck)"
                                >
                                    <Trash2 />
                                    Delete Deck
                                </DropdownMenuItem>
                            </DropdownMenuGroup>
                        </template>
                    </DropdownMenuContent>
                </DropdownMenu>
            </div>
        </CardFooter>
    </Card>
</template>
