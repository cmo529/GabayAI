<script setup lang="ts">
import { computed } from 'vue';

const props = withDefaults(
    defineProps<{
        size?: 'sm' | 'md' | 'lg';
        showWordmark?: boolean;
        mono?: boolean;
    }>(),
    {
        size: 'md',
        showWordmark: true,
        mono: false,
    },
);

const boxSizeClass = computed(() => {
    switch (props.size) {
        case 'sm':
            return 'size-6 rounded-md';
        case 'lg':
            return 'size-10 rounded-xl';
        default:
            return 'size-7 rounded-lg';
    }
});

const svgSizeClass = computed(() => {
    switch (props.size) {
        case 'sm':
            return 'size-4';
        case 'lg':
            return 'size-6.5';
        default:
            return 'size-4.5';
    }
});

const wordmarkClass = computed(() => {
    switch (props.size) {
        case 'sm':
            return 'text-sm';
        case 'lg':
            return 'text-xl';
        default:
            return 'text-base';
    }
});
</script>

<template>
    <span class="inline-flex items-center gap-2.5 select-none">
        <span
            class="inline-flex shrink-0 items-center justify-center border border-border/80 bg-secondary/90 shadow-2xs transition-transform duration-200 group-hover:scale-105"
            :class="boxSizeClass"
        >
            <svg viewBox="0 0 256 256" :class="svgSizeClass" aria-hidden="true">
                <path
                    :class="props.mono ? 'fill-current' : 'fill-foreground'"
                    d="M231.31 116 A104 104 0 1 1 180 37.93 L158 76.04 A60 60 0 1 0 181.07 156 H132 V116 Z"
                />
                <polygon
                    :class="props.mono ? 'fill-current opacity-85' : 'fill-brand-spark'"
                    points="206,46 228,68 206,90 184,68"
                />
            </svg>
        </span>
        <span v-if="props.showWordmark" class="font-bold tracking-tight text-foreground" :class="wordmarkClass">
            Gabay<span :class="props.mono ? 'text-current' : 'text-primary'">AI</span>
        </span>
    </span>
</template>
