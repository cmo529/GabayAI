<script setup lang="ts">
import { Check, ChevronsUpDown, Loader2, Plus, Tag, X } from '@/components/icons';
import { computed, onMounted, ref, watch } from 'vue';

import { Button } from '@/components/ui/button';
import {
    Combobox,
    ComboboxAnchor,
    ComboboxGroup,
    ComboboxInput,
    ComboboxItem,
    ComboboxItemIndicator,
    ComboboxList,
    ComboboxSeparator,
    ComboboxTrigger,
    ComboboxViewport,
} from '@/components/ui/combobox';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import type { TagSummary } from '@/types/gabay';

const props = withDefaults(
    defineProps<{
        modelValue: number | null;
        tags: TagSummary[];
        id?: string;
        placeholder?: string;
        disabled?: boolean;
        invalid?: boolean;
        inDialog?: boolean;
    }>(),
    {
        id: undefined,
        placeholder: 'Select or create a tag…',
        disabled: false,
        invalid: false,
        inDialog: false,
    },
);

const emit = defineEmits<{
    'update:modelValue': [value: number | null];
    created: [tag: TagSummary];
}>();

const { notifyApiError } = useToast();

const open = ref(false);
const searchQuery = ref('');
const creating = ref(false);
const createError = ref<string | null>(null);
const rootRef = ref<HTMLElement | null>(null);
const detectedInDialog = ref(false);

onMounted(() => {
    detectedInDialog.value = Boolean(rootRef.value?.closest('[role="dialog"]'));
});

const disablePortal = computed(() => props.inDialog || detectedInDialog.value);

const sortedTags = computed(() =>
    [...props.tags].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' })),
);

const selectedTag = computed(() => props.tags.find((tag) => tag.id === props.modelValue) ?? null);

const cleanedQuery = computed(() => searchQuery.value.trim().replace(/\s+/g, ' '));

const filteredTags = computed(() => {
    const query = cleanedQuery.value.toLowerCase();
    if (!query) {
        return sortedTags.value;
    }
    return sortedTags.value.filter((tag) => tag.name.toLowerCase().includes(query));
});

const hasExactMatch = computed(() => {
    const query = cleanedQuery.value.toLowerCase();
    if (!query) return false;
    return props.tags.some((tag) => tag.name.toLowerCase() === query);
});

const isQueryTooLong = computed(() => cleanedQuery.value.length > 60);

const canCreate = computed(() => cleanedQuery.value.length > 0 && !isQueryTooLong.value && !hasExactMatch.value);

watch(open, (isOpen) => {
    if (!isOpen) {
        searchQuery.value = '';
        createError.value = null;
    }
});

function selectTag(tagId: number): void {
    emit('update:modelValue', tagId);
    open.value = false;
}

function clearSelection(): void {
    emit('update:modelValue', null);
    open.value = false;
}

async function handleCreateTag(): Promise<void> {
    if (creating.value || !canCreate.value) return;

    const name = cleanedQuery.value;
    creating.value = true;
    createError.value = null;

    try {
        const response = await fetch('/tags', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
            body: JSON.stringify({ name }),
        });

        if (!response.ok) {
            const message = await extractResponseErrorMessage(response, 'Could not create tag.');
            createError.value = message;
            notifyApiError(message, { fallbackTitle: 'Could not create tag' });
            return;
        }

        const payload = (await response.json()) as { tag: TagSummary; created: boolean };
        emit('created', payload.tag);
        emit('update:modelValue', payload.tag.id);
        open.value = false;
    } catch (err) {
        const message = parseUnknownErrorMessage(err, 'Could not create tag.');
        createError.value = message;
        notifyApiError(message, { fallbackTitle: 'Could not create tag' });
    } finally {
        creating.value = false;
    }
}
</script>

<template>
    <div ref="rootRef" class="w-full">
        <Combobox
            v-model:open="open"
            :model-value="props.modelValue ?? undefined"
            :ignore-filter="true"
            :reset-search-term-on-blur="false"
            :reset-search-term-on-select="false"
            :disabled="props.disabled"
        >
            <ComboboxAnchor class="w-full">
                <ComboboxTrigger as-child>
                    <Button
                        :id="props.id"
                        type="button"
                        variant="outline"
                        role="combobox"
                        :aria-expanded="open"
                        :aria-invalid="props.invalid"
                        :disabled="props.disabled"
                        class="h-9 w-full justify-between px-3 font-normal shadow-xs"
                    >
                        <span class="flex min-w-0 items-center gap-2 truncate">
                            <Tag class="size-3.5 shrink-0 text-muted-foreground" />
                            <span v-if="selectedTag" class="truncate text-foreground">{{ selectedTag.name }}</span>
                            <span v-else class="truncate text-muted-foreground">{{ props.placeholder }}</span>
                        </span>
                        <ChevronsUpDown class="size-4 shrink-0 opacity-50" />
                    </Button>
                </ComboboxTrigger>
            </ComboboxAnchor>

            <ComboboxList :disable-portal="disablePortal">
                <ComboboxInput v-model="searchQuery" placeholder="Search or type a new tag…" :disabled="creating" />

                <ComboboxViewport>
                    <ComboboxGroup v-if="filteredTags.length > 0">
                        <ComboboxItem
                            v-for="tag in filteredTags"
                            :key="tag.id"
                            :value="tag.id"
                            @select.prevent="selectTag(tag.id)"
                        >
                            <Tag class="size-3.5 shrink-0 text-muted-foreground" />
                            <span class="min-w-0 flex-1 truncate">{{ tag.name }}</span>
                            <span v-if="tag.decks_count > 0" class="font-mono text-[11px] text-muted-foreground">
                                {{ tag.decks_count }}
                            </span>
                            <ComboboxItemIndicator v-if="props.modelValue === tag.id">
                                <Check class="size-4 text-primary" />
                            </ComboboxItemIndicator>
                        </ComboboxItem>
                    </ComboboxGroup>

                    <ComboboxSeparator
                        v-if="filteredTags.length > 0 && (canCreate || (props.modelValue !== null && !cleanedQuery))"
                    />

                    <ComboboxGroup v-if="canCreate">
                        <ComboboxItem value="__create__" :disabled="creating" @select.prevent="handleCreateTag">
                            <Loader2 v-if="creating" class="size-3.5 shrink-0 animate-spin text-primary" />
                            <Plus v-else class="size-3.5 shrink-0 text-primary" />
                            <span class="truncate font-medium text-foreground">
                                {{ creating ? `Creating "${cleanedQuery}"…` : `Create "${cleanedQuery}"` }}
                            </span>
                        </ComboboxItem>
                    </ComboboxGroup>

                    <ComboboxGroup v-if="props.modelValue !== null && !cleanedQuery">
                        <ComboboxItem value="__clear__" @select.prevent="clearSelection">
                            <X class="size-3.5 shrink-0 text-muted-foreground" />
                            <span class="text-muted-foreground">Remove tag (Untagged)</span>
                        </ComboboxItem>
                    </ComboboxGroup>

                    <div v-if="isQueryTooLong" class="px-3 py-3 text-center text-xs text-destructive">
                        Tag name must be 60 characters or fewer.
                    </div>
                    <div
                        v-else-if="filteredTags.length === 0 && !canCreate"
                        class="px-3 py-4 text-center text-xs text-muted-foreground"
                    >
                        No tags yet. Type a name above to create one.
                    </div>
                </ComboboxViewport>

                <p v-if="createError" class="border-t border-border px-3 py-2 text-xs text-destructive">
                    {{ createError }}
                </p>
            </ComboboxList>
        </Combobox>
    </div>
</template>
