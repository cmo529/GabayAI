<script setup lang="ts">
import { Link } from '@inertiajs/vue3';

import { AlertCircle, AlertTriangle, CheckCircle2, Sparkles, X } from '@/components/icons';
import { type ToastItem, type ToastVariant, useToast } from '@/composables/useToast';

const { toasts, dismissToast, pauseToast, resumeToast } = useToast();

function cardClass(variant: ToastVariant): string {
    switch (variant) {
        case 'destructive':
            return 'border-danger-border';
        case 'warning':
            return 'border-warning-border';
        case 'success':
            return 'border-success-border';
        case 'info':
            return 'border-info-border';
        case 'default':
            return 'border-border';
    }
}

function iconWrapClass(variant: ToastVariant): string {
    switch (variant) {
        case 'destructive':
            return 'border-danger-border bg-danger-subtle text-destructive';
        case 'warning':
            return 'border-warning-border bg-warning-subtle text-warning';
        case 'success':
            return 'border-success-border bg-success-subtle text-success';
        case 'info':
            return 'border-info-border bg-info-subtle text-info';
        case 'default':
            return 'border-accent-border bg-accent-tint text-primary';
    }
}

function handleActionClick(toast: ToastItem): void {
    toast.action?.onClick?.();
    dismissToast(toast.id);
}
</script>

<template>
    <div
        aria-live="polite"
        aria-label="Notifications"
        class="pointer-events-none fixed right-4 bottom-4 z-50 flex w-[calc(100vw-2rem)] max-w-sm flex-col gap-2.5 sm:right-5 sm:bottom-5"
    >
        <TransitionGroup name="toast-stack">
            <div
                v-for="toast in toasts"
                :key="toast.id"
                :role="toast.variant === 'destructive' ? 'alert' : 'status'"
                class="pointer-events-auto flex items-start gap-3 rounded-xl border bg-card/95 p-3.5 text-card-foreground shadow-lg backdrop-blur-md"
                :class="cardClass(toast.variant)"
                @mouseenter="pauseToast(toast.id)"
                @mouseleave="resumeToast(toast.id)"
                @focusin="pauseToast(toast.id)"
                @focusout="resumeToast(toast.id)"
            >
                <div
                    class="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-lg border"
                    :class="iconWrapClass(toast.variant)"
                >
                    <AlertCircle v-if="toast.variant === 'destructive'" animate-on-mount class="size-4" />
                    <AlertTriangle v-else-if="toast.variant === 'warning'" animate-on-mount class="size-4" />
                    <CheckCircle2 v-else-if="toast.variant === 'success'" animate-on-mount class="size-4" />
                    <Sparkles v-else animate-on-mount class="size-4" />
                </div>

                <div class="min-w-0 flex-1">
                    <p class="text-sm leading-snug font-semibold text-foreground">
                        {{ toast.title }}
                    </p>
                    <p
                        v-if="toast.description"
                        class="mt-0.5 text-xs leading-relaxed break-words text-muted-foreground"
                    >
                        {{ toast.description }}
                    </p>
                    <div v-if="toast.action" class="mt-2">
                        <Link
                            v-if="toast.action.href"
                            :href="toast.action.href"
                            class="inline-flex items-center text-xs font-semibold text-primary underline-offset-4 hover:underline"
                            @click="dismissToast(toast.id)"
                        >
                            {{ toast.action.label }}
                        </Link>
                        <button
                            v-else
                            type="button"
                            class="inline-flex items-center text-xs font-semibold text-primary underline-offset-4 hover:underline"
                            @click="handleActionClick(toast)"
                        >
                            {{ toast.action.label }}
                        </button>
                    </div>
                </div>

                <button
                    type="button"
                    aria-label="Dismiss notification"
                    class="-mr-1 -mt-1 inline-flex size-6 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                    @click="dismissToast(toast.id)"
                >
                    <X class="size-3.5" />
                </button>
            </div>
        </TransitionGroup>
    </div>
</template>
