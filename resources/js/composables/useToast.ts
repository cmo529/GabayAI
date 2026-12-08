import { ref } from 'vue';

import { classifyApiError, parseUnknownErrorMessage } from '@/lib/apiErrors';

export type ToastVariant = 'default' | 'success' | 'info' | 'warning' | 'destructive';

export interface ToastAction {
    label: string;
    href?: string;
    onClick?: () => void;
}

export interface ToastInput {
    key?: string;
    variant?: ToastVariant;
    title: string;
    description?: string;
    duration?: number;
    action?: ToastAction;
}

export interface ToastItem {
    id: string;
    key?: string;
    variant: ToastVariant;
    title: string;
    description?: string;
    duration: number;
    remainingMs: number;
    paused: boolean;
    createdAt: number;
    action?: ToastAction;
}

const MAX_TOASTS = 5;
const DEDUPE_WINDOW_MS = 3000;

const DEFAULT_DURATIONS: Record<ToastVariant, number> = {
    default: 5000,
    success: 5000,
    info: 5500,
    warning: 8000,
    destructive: 9500,
};

const toasts = ref<ToastItem[]>([]);
const timers = new Map<string, number>();
const timerStartedAt = new Map<string, number>();
const recentSignatures = new Map<string, number>();

let nextId = 1;

function clearTimer(id: string): void {
    const timer = timers.get(id);
    if (timer !== undefined && typeof window !== 'undefined') {
        window.clearTimeout(timer);
    }
    timers.delete(id);
    timerStartedAt.delete(id);
}

function scheduleDismiss(id: string, delayMs: number): void {
    if (typeof window === 'undefined' || delayMs <= 0) return;
    clearTimer(id);
    timerStartedAt.set(id, Date.now());
    const timer = window.setTimeout(() => {
        dismissToast(id);
    }, delayMs);
    timers.set(id, timer);
}

export function addToast(input: ToastInput): string {
    const variant: ToastVariant = input.variant ?? 'default';
    const duration = input.duration ?? DEFAULT_DURATIONS[variant];
    const now = Date.now();

    if (input.key) {
        const existing = toasts.value.find((item) => item.key === input.key);
        if (existing) {
            clearTimer(existing.id);
            existing.variant = variant;
            existing.title = input.title;
            existing.description = input.description;
            existing.duration = duration;
            existing.remainingMs = duration;
            existing.paused = false;
            existing.createdAt = now;
            existing.action = input.action;
            scheduleDismiss(existing.id, duration);
            return existing.id;
        }
    }

    const signature = `${variant}::${input.title}::${input.description ?? ''}`;
    const lastSeen = recentSignatures.get(signature);
    if (lastSeen !== undefined && now - lastSeen < DEDUPE_WINDOW_MS) {
        const activeDuplicate = toasts.value.find(
            (item) => `${item.variant}::${item.title}::${item.description ?? ''}` === signature,
        );
        if (activeDuplicate) {
            return activeDuplicate.id;
        }
    }

    for (const [sig, ts] of recentSignatures.entries()) {
        if (now - ts > DEDUPE_WINDOW_MS * 2) {
            recentSignatures.delete(sig);
        }
    }
    recentSignatures.set(signature, now);

    const id = `toast-${nextId++}`;
    const item: ToastItem = {
        id,
        key: input.key,
        variant,
        title: input.title,
        description: input.description,
        duration,
        remainingMs: duration,
        paused: false,
        createdAt: now,
        action: input.action,
    };

    const updated = [...toasts.value, item];
    while (updated.length > MAX_TOASTS) {
        const dropped = updated.shift();
        if (dropped) {
            clearTimer(dropped.id);
        }
    }
    toasts.value = updated;

    scheduleDismiss(id, duration);
    return id;
}

export function dismissToast(id: string): void {
    clearTimer(id);
    toasts.value = toasts.value.filter((item) => item.id !== id);
}

export function dismissToastByKey(key: string): void {
    const matching = toasts.value.filter((item) => item.key === key);
    for (const item of matching) {
        clearTimer(item.id);
    }
    if (matching.length > 0) {
        toasts.value = toasts.value.filter((item) => item.key !== key);
    }
}

export function pauseToast(id: string): void {
    const item = toasts.value.find((t) => t.id === id);
    if (!item || item.paused || item.duration <= 0) return;
    const started = timerStartedAt.get(id);
    if (started !== undefined) {
        const elapsed = Date.now() - started;
        item.remainingMs = Math.max(800, item.remainingMs - elapsed);
    }
    clearTimer(id);
    item.paused = true;
}

export function resumeToast(id: string): void {
    const item = toasts.value.find((t) => t.id === id);
    if (!item || !item.paused || item.duration <= 0) return;
    item.paused = false;
    scheduleDismiss(id, item.remainingMs);
}

export function clearToasts(): void {
    for (const item of toasts.value) {
        clearTimer(item.id);
    }
    toasts.value = [];
}

export function toastSuccess(
    title: string,
    description?: string,
    options?: Omit<ToastInput, 'variant' | 'title' | 'description'>,
): string {
    return addToast({ ...options, variant: 'success', title, description });
}

export function toastInfo(
    title: string,
    description?: string,
    options?: Omit<ToastInput, 'variant' | 'title' | 'description'>,
): string {
    return addToast({ ...options, variant: 'info', title, description });
}

export function toastWarning(
    title: string,
    description?: string,
    options?: Omit<ToastInput, 'variant' | 'title' | 'description'>,
): string {
    return addToast({ ...options, variant: 'warning', title, description });
}

export function toastError(
    title: string,
    description?: string,
    options?: Omit<ToastInput, 'variant' | 'title' | 'description'>,
): string {
    return addToast({ ...options, variant: 'destructive', title, description });
}

export function notifyApiError(
    errOrMessage: unknown,
    options?: {
        fallbackTitle?: string;
        fallbackMessage?: string;
        key?: string;
        action?: ToastAction;
        duration?: number;
    },
): string {
    const raw = parseUnknownErrorMessage(errOrMessage, options?.fallbackMessage ?? 'An unexpected API error occurred.');
    const classified = classifyApiError(raw, options?.fallbackTitle);
    return addToast({
        key: options?.key,
        variant: classified.variant,
        title: classified.title,
        description: classified.description,
        action: options?.action,
        duration: options?.duration,
    });
}

export function useToast() {
    return {
        toasts,
        addToast,
        dismissToast,
        dismissToastByKey,
        pauseToast,
        resumeToast,
        clearToasts,
        toastSuccess,
        toastInfo,
        toastWarning,
        toastError,
        notifyApiError,
    };
}
