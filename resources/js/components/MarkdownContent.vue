<script setup lang="ts">
import type { HTMLAttributes } from 'vue';
import { computed } from 'vue';

import { renderMarkdownWithMath } from '@/lib/markdown';
import { cn } from '@/lib/utils';

const props = withDefaults(
    defineProps<{
        content: string;
        size?: 'lg' | 'base' | 'sm' | 'xs';
        inline?: boolean;
        class?: HTMLAttributes['class'];
    }>(),
    {
        size: 'sm',
        inline: false,
    },
);

const renderedHtml = computed(() => renderMarkdownWithMath(props.content, { inline: props.inline }));

const sizeClasses = computed(() => {
    switch (props.size) {
        case 'lg':
            return 'text-xl leading-relaxed sm:text-2xl';
        case 'base':
            return 'text-base leading-relaxed';
        case 'xs':
            return 'markdown-content-xs text-xs leading-relaxed';
        case 'sm':
        default:
            return 'text-sm leading-relaxed';
    }
});
</script>

<template>
    <!-- eslint-disable-next-line vue/no-v-html -->
    <div
        :class="cn('markdown-content min-w-0 break-words text-foreground', sizeClasses, props.class)"
        v-html="renderedHtml"
    />
</template>
