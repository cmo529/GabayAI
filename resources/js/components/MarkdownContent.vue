<script lang="ts">
import { Marked } from 'marked';

const markdown = new Marked({
    gfm: true,
    breaks: true,
});
</script>

<script setup lang="ts">
import DOMPurify from 'dompurify';
import type { HTMLAttributes } from 'vue';
import { computed } from 'vue';

import { cn } from '@/lib/utils';

const props = withDefaults(
    defineProps<{
        content: string;
        size?: 'sm' | 'xs';
        class?: HTMLAttributes['class'];
    }>(),
    {
        size: 'sm',
    },
);

const renderedHtml = computed(() => {
    const source = props.content.trim();
    if (!source) {
        return '';
    }

    const rawHtml = markdown.parse(source, { async: false });
    if (typeof window === 'undefined' || !DOMPurify.isSupported) {
        return '';
    }

    return DOMPurify.sanitize(rawHtml, {
        USE_PROFILES: { html: true },
        FORBID_TAGS: ['style', 'script', 'iframe', 'form', 'input', 'textarea', 'select', 'button'],
        FORBID_ATTR: ['style', 'onerror', 'onload'],
    });
});
</script>

<template>
    <!-- eslint-disable-next-line vue/no-v-html -->
    <div
        :class="
            cn(
                'markdown-content min-w-0 break-words text-foreground',
                size === 'xs' ? 'markdown-content-xs text-xs leading-relaxed' : 'text-sm leading-relaxed',
                props.class,
            )
        "
        v-html="renderedHtml"
    />
</template>
