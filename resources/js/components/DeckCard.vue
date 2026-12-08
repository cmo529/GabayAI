<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { BookOpen, Download, Ellipsis, Eye, HelpCircle, Pencil, Tag, Trash2 } from '@/components/icons';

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
        slow?: boolean;
        activeNotice?: DeckGenerationNotice;
    }>(),
    {
        showTagBadge: true,
        slow: false,
        activeNotice: undefined,
    },
);

const emit = defineEmits<{
    edit: [deck: DeckSummary];
    delete: [deck: DeckSummary];
    selectTag: [tagId: number];
}>();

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
                    <Badge :variant="statusBadgeVariant(props.deck.status)" class="shrink-0 capitalize">
                        <span
                            v-if="props.deck.status === 'processing'"
                            class="size-1.5 animate-pulse rounded-full bg-current"
                            aria-hidden="true"
                        />
                        {{ props.deck.status }}
                    </Badge>
                </div>
                <CardDescription v-if="props.deck.description" class="line-clamp-2 text-xs">
                    {{ props.deck.description }}
                </CardDescription>
            </CardHeader>
        </div>

        <CardContent class="flex flex-col gap-3 px-5">
            <p class="truncate font-mono text-[11px] text-muted-foreground">Model: {{ props.deck.model_name }}</p>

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
                    (props.showTagBadge && props.deck.tag_name && props.deck.tag_id !== null) ||
                    props.deck.total_cards > 0 ||
                    props.deck.due_cards > 0 ||
                    props.deck.quiz_count > 0
                "
                class="flex flex-wrap items-center gap-1.5"
            >
                <Badge
                    v-if="props.showTagBadge && props.deck.tag_name && props.deck.tag_id !== null"
                    as-child
                    variant="outline"
                    class="text-[11px]"
                >
                    <button
                        type="button"
                        class="cursor-pointer hover:border-accent-border hover:bg-accent-tint/60"
                        @click="emit('selectTag', props.deck.tag_id)"
                    >
                        <Tag class="size-3 text-muted-foreground" />
                        <span class="max-w-36 truncate">{{ props.deck.tag_name }}</span>
                    </button>
                </Badge>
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
                <DropdownMenuContent align="end" class="w-44">
                    <DropdownMenuGroup>
                        <DropdownMenuItem as-child>
                            <Link :href="`/decks/${props.deck.id}`" prefetch>
                                <Eye />
                                Inspect Deck
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="props.deck.total_cards > 0 || props.deck.quiz_count > 0" as-child>
                            <a :href="`/decks/${props.deck.id}/cards/export`" download>
                                <Download />
                                Export JSON
                            </a>
                        </DropdownMenuItem>
                    </DropdownMenuGroup>

                    <DropdownMenuSeparator />

                    <DropdownMenuGroup>
                        <DropdownMenuItem @select="emit('edit', props.deck)">
                            <Pencil />
                            Edit Deck
                        </DropdownMenuItem>
                        <DropdownMenuItem variant="destructive" @select="emit('delete', props.deck)">
                            <Trash2 />
                            Delete Deck
                        </DropdownMenuItem>
                    </DropdownMenuGroup>
                </DropdownMenuContent>
            </DropdownMenu>
        </CardFooter>
    </Card>
</template>
