<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { ChevronLeft, ChevronRight } from '@/components/icons';
import { computed } from 'vue';

import { Button } from '@/components/ui/button';
import type { PaginatedData, PaginationLink } from '@/types/gabay';

const props = defineProps<{
    pagination: PaginatedData<unknown>;
    noun?: string;
}>();

const pageLinks = computed(() =>
    props.pagination.links.filter((link) => !link.label.includes('Previous') && !link.label.includes('Next')),
);

function isEllipsis(link: PaginationLink): boolean {
    return link.url === null && link.label === '...';
}
</script>

<template>
    <div
        v-if="pagination.total > 0"
        class="flex flex-col items-center justify-between gap-3 border-t border-border/80 px-5 py-3.5 sm:flex-row"
    >
        <p class="text-xs text-muted-foreground">
            Showing
            <span class="font-mono font-medium text-foreground">{{ pagination.from ?? 0 }}</span>
            –
            <span class="font-mono font-medium text-foreground">{{ pagination.to ?? 0 }}</span>
            of
            <span class="font-mono font-medium text-foreground">{{ pagination.total }}</span>
            {{ noun ?? 'results' }}
        </p>

        <nav v-if="pagination.last_page > 1" aria-label="Pagination" class="flex flex-wrap items-center gap-1">
            <Button v-if="pagination.prev_page_url" as-child variant="outline" size="xs">
                <Link :href="pagination.prev_page_url" preserve-scroll>
                    <ChevronLeft class="size-3.5" />
                    Prev
                </Link>
            </Button>
            <Button v-else variant="outline" size="xs" disabled>
                <ChevronLeft class="size-3.5" />
                Prev
            </Button>

            <template v-for="(link, idx) in pageLinks" :key="`${idx}-${link.label}`">
                <span v-if="isEllipsis(link)" class="px-1.5 text-xs text-muted-foreground">…</span>
                <Button
                    v-else-if="link.url"
                    as-child
                    :variant="link.active ? 'secondary' : 'ghost'"
                    size="xs"
                    :class="
                        link.active
                            ? 'border border-accent-border bg-accent-tint font-semibold text-foreground'
                            : 'text-muted-foreground'
                    "
                >
                    <Link :href="link.url" preserve-scroll>{{ link.label }}</Link>
                </Button>
            </template>

            <Button v-if="pagination.next_page_url" as-child variant="outline" size="xs">
                <Link :href="pagination.next_page_url" preserve-scroll>
                    Next
                    <ChevronRight class="size-3.5" />
                </Link>
            </Button>
            <Button v-else variant="outline" size="xs" disabled>
                Next
                <ChevronRight class="size-3.5" />
            </Button>
        </nav>
    </div>
</template>
