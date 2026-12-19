<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3';
import { echo } from '@laravel/echo-vue';
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';

import {
    BarChart3,
    Check,
    Globe,
    History,
    Layers,
    LogOut,
    Moon,
    Palette,
    Plus,
    Settings,
    Shield,
    Sparkles,
    Sun,
    User,
} from '@/components/icons';
import BrandMark from '@/components/BrandMark.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuGroup,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { ToastViewport } from '@/components/ui/toast';
import { recordDeckNotice } from '@/composables/useDeckGenerationMonitor';
import { useTheme } from '@/composables/useTheme';
import { useToast } from '@/composables/useToast';
import { clearOfflineReviews } from '@/lib/offlineReviewQueue';
import { clearOfflineStudyCaches } from '@/lib/pwa';
import type { AuthUser, DeckGenerationNotice } from '@/types/gabay';

const props = withDefaults(
    defineProps<{
        immersive?: boolean;
        fullWidth?: boolean;
    }>(),
    {
        immersive: false,
        fullWidth: false,
    },
);

const page = usePage<{
    name: string;
    auth?: { user: AuthUser | null };
}>();

const { theme, colorTheme, colorThemes, setColorTheme, toggleTheme } = useTheme();
const { toastSuccess, toastWarning, toastError, notifyApiError, dismissToastByKey } = useToast();

const user = computed(() => page.props.auth?.user ?? null);
const currentUrl = computed(() => page.url);
const userInitials = computed(() => {
    const raw = user.value?.name?.trim() ?? '';
    if (!raw) return 'U';
    const parts = raw.split(/\s+/).slice(0, 2);
    return parts.map((p) => p[0]?.toUpperCase() ?? '').join('') || 'U';
});

let lastHandledFlashRef: unknown = null;

watch(
    () => page.flash as Record<string, unknown> | undefined,
    (flash) => {
        if (!flash || flash === lastHandledFlashRef) return;
        lastHandledFlashRef = flash;

        if (typeof flash.toast === 'string' && flash.toast.trim().length > 0) {
            toastSuccess(flash.toast.trim());
        }
        if (typeof flash.error === 'string' && flash.error.trim().length > 0) {
            notifyApiError(flash.error.trim(), { fallbackTitle: 'Request failed' });
        }
    },
    { immediate: true },
);

let activeChannelName: string | null = null;
let activeNoticeHandler: ((payload: DeckGenerationNotice) => void) | null = null;

function stopEchoNoticeListener(): void {
    if (typeof window === 'undefined' || !activeChannelName || !activeNoticeHandler) {
        activeChannelName = null;
        activeNoticeHandler = null;
        return;
    }
    try {
        echo().private(activeChannelName).stopListening('.DeckGenerationNotified', activeNoticeHandler);
    } catch {
        // Ignore teardown errors when Echo is disconnected or unavailable.
    }
    activeChannelName = null;
    activeNoticeHandler = null;
}

watch(
    () => user.value?.id,
    (userId) => {
        stopEchoNoticeListener();
        if (typeof window === 'undefined' || !userId) return;

        const channelName = `users.${userId}.notifications`;
        const handler = (payload: DeckGenerationNotice): void => {
            recordDeckNotice(payload);

            const targetPath = `/decks/${payload.deck_id}`;
            const currentPath = currentUrl.value.split('?')[0];
            if (currentPath === targetPath) {
                router.reload({ only: ['deck'] });
            } else if (currentPath === '/dashboard') {
                router.reload({ only: ['decks'] });
            }

            const action = currentPath === targetPath ? undefined : { label: 'View Deck', href: targetPath };

            if (payload.code === 'slow_generation') {
                toastWarning(payload.title, payload.message, {
                    key: `deck-${payload.deck_id}-slow`,
                    duration: 10_000,
                    action,
                });
                return;
            }

            if (payload.level === 'error') {
                dismissToastByKey(`deck-${payload.deck_id}-slow`);
                toastError(payload.title, payload.message, {
                    key: `deck-${payload.deck_id}-api`,
                    duration: 10_000,
                    action,
                });
                return;
            }

            toastWarning(payload.title, payload.message, {
                key: `deck-${payload.deck_id}-api`,
                duration: 8_500,
                action,
            });
        };

        try {
            echo().private(channelName).listen('.DeckGenerationNotified', handler);
            activeChannelName = channelName;
            activeNoticeHandler = handler;
        } catch {
            // Ignore if Echo is not initialized yet.
        }
    },
    { immediate: true },
);

const removeRouterListeners: Array<() => void> = [];

onMounted(() => {
    removeRouterListeners.push(
        router.on('networkError', (event) => {
            notifyApiError(event.detail.error, {
                fallbackTitle: 'Network error',
                fallbackMessage: 'Unable to reach the server. Please check your connection and try again.',
            });
        }),
        router.on('httpException', (event) => {
            const res = event.detail.response;
            const data = res?.data;
            let message = '';

            if (typeof data === 'string') {
                const trimmed = data.trim();
                if (trimmed.startsWith('{')) {
                    try {
                        const parsed = JSON.parse(trimmed) as { message?: unknown; error?: unknown };
                        if (typeof parsed.message === 'string') message = parsed.message;
                        else if (typeof parsed.error === 'string') message = parsed.error;
                    } catch {
                        // Fall back to status message.
                    }
                } else if (trimmed && !trimmed.startsWith('<')) {
                    message = trimmed;
                }
            } else if (data && typeof data === 'object') {
                const record = data as Record<string, unknown>;
                if (typeof record.message === 'string') message = record.message;
                else if (typeof record.error === 'string') message = record.error;
            }

            notifyApiError(message || `Server returned HTTP ${res?.status ?? 500}.`, {
                fallbackTitle: 'Server error',
            });
        }),
    );
});

onBeforeUnmount(() => {
    stopEchoNoticeListener();
    while (removeRouterListeners.length > 0) {
        removeRouterListeners.pop()?.();
    }
});

const ROUTE_DEPTH: Record<string, number> = {
    Dashboard: 0,
    'Analytics/Show': 0,
    'Decks/PublicIndex': 0,
    'Decks/Show': 1,
    'Decks/Create': 1,
    'Decks/Print': 2,
    'Settings/Edit': 1,
    'Admin/Users': 1,
    'Admin/AuditLogs': 1,
    'Admin/AiSettings': 1,
    'Study/Show': 2,
    'Quiz/Show': 2,
};

const pageTransitionName = ref<'page-fade' | 'page-forward' | 'page-back'>('page-fade');
const pageKey = computed(() => `${page.component}:${page.url}`);

watch(
    () => page.component,
    (nextComponent, prevComponent) => {
        if (!prevComponent || nextComponent === prevComponent) {
            pageTransitionName.value = 'page-fade';
            return;
        }
        const prevDepth = ROUTE_DEPTH[prevComponent] ?? 1;
        const nextDepth = ROUTE_DEPTH[nextComponent] ?? 1;
        if (nextDepth > prevDepth) {
            pageTransitionName.value = 'page-forward';
        } else if (nextDepth < prevDepth) {
            pageTransitionName.value = 'page-back';
        } else {
            pageTransitionName.value = 'page-fade';
        }
    },
    { flush: 'sync' },
);

function isActive(prefix: string): boolean {
    if (prefix === '/dashboard') {
        return (
            currentUrl.value === '/dashboard' ||
            (currentUrl.value.startsWith('/decks') && !currentUrl.value.startsWith('/decks/create'))
        );
    }
    return currentUrl.value.startsWith(prefix);
}

function logout(): void {
    void clearOfflineStudyCaches();
    void clearOfflineReviews();
    router.post('/logout');
}
</script>

<template>
    <div class="flex min-h-dvh flex-col bg-background text-foreground">
        <Transition name="header-slide">
            <header
                v-if="!props.immersive"
                class="sticky top-0 z-30 border-b border-border/80 bg-background/85 backdrop-blur-md"
            >
                <div class="mx-auto flex h-14 max-w-7xl items-center justify-between gap-2 px-3 sm:gap-4 sm:px-6">
                    <div class="flex min-w-0 shrink-0 items-center gap-4">
                        <Link href="/dashboard" prefetch class="group flex items-center">
                            <BrandMark />
                        </Link>

                        <nav aria-label="Primary" class="hidden items-center gap-1 sm:flex">
                            <Button
                                as-child
                                size="sm"
                                :variant="isActive('/dashboard') ? 'secondary' : 'ghost'"
                                :class="
                                    isActive('/dashboard')
                                        ? 'border border-accent-border bg-accent-tint font-semibold text-foreground hover:bg-accent-tint/80'
                                        : 'text-muted-foreground'
                                "
                            >
                                <Link href="/dashboard" prefetch>
                                    <Layers />
                                    My Decks
                                </Link>
                            </Button>

                            <Button
                                as-child
                                size="sm"
                                :variant="isActive('/community') ? 'secondary' : 'ghost'"
                                :class="
                                    isActive('/community')
                                        ? 'border border-accent-border bg-accent-tint font-semibold text-foreground hover:bg-accent-tint/80'
                                        : 'text-muted-foreground'
                                "
                            >
                                <Link href="/community" prefetch>
                                    <Globe />
                                    Public Library
                                </Link>
                            </Button>

                            <Button
                                as-child
                                size="sm"
                                :variant="isActive('/analytics') ? 'secondary' : 'ghost'"
                                :class="
                                    isActive('/analytics')
                                        ? 'border border-accent-border bg-accent-tint font-semibold text-foreground hover:bg-accent-tint/80'
                                        : 'text-muted-foreground'
                                "
                            >
                                <Link href="/analytics" prefetch>
                                    <BarChart3 />
                                    Analytics
                                </Link>
                            </Button>

                            <Button
                                v-if="user?.role === 'admin'"
                                as-child
                                size="sm"
                                :variant="isActive('/admin') ? 'secondary' : 'ghost'"
                                :class="
                                    isActive('/admin')
                                        ? 'border border-accent-border bg-accent-tint font-semibold text-foreground hover:bg-accent-tint/80'
                                        : 'text-muted-foreground'
                                "
                            >
                                <Link href="/admin/users" prefetch>
                                    <Shield />
                                    Admin
                                </Link>
                            </Button>
                        </nav>
                    </div>

                    <div class="flex items-center gap-1.5 sm:gap-2">
                        <Button
                            as-child
                            size="sm"
                            variant="ghost"
                            class="px-2 text-muted-foreground sm:hidden"
                            aria-label="Analytics"
                        >
                            <Link href="/analytics" prefetch>
                                <BarChart3 />
                            </Link>
                        </Button>

                        <Button
                            as-child
                            size="sm"
                            variant="ghost"
                            class="px-2 text-muted-foreground sm:hidden"
                            aria-label="Public Library"
                        >
                            <Link href="/community" prefetch>
                                <Globe />
                            </Link>
                        </Button>

                        <Button
                            as-child
                            size="sm"
                            :variant="isActive('/settings') ? 'secondary' : 'ghost'"
                            :class="[
                                'px-2 sm:px-2.5',
                                isActive('/settings')
                                    ? 'border border-accent-border bg-accent-tint font-semibold text-foreground hover:bg-accent-tint/80'
                                    : 'text-muted-foreground',
                            ]"
                        >
                            <Link href="/settings" aria-label="Settings">
                                <Settings />
                                <span class="hidden sm:inline">Settings</span>
                            </Link>
                        </Button>

                        <DropdownMenu>
                            <DropdownMenuTrigger as-child>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="icon-sm"
                                    aria-label="Choose color theme"
                                    title="Color theme"
                                >
                                    <Palette />
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end" class="w-56">
                                <DropdownMenuLabel class="text-xs font-medium text-muted-foreground">
                                    Color theme
                                </DropdownMenuLabel>
                                <DropdownMenuSeparator />
                                <DropdownMenuGroup>
                                    <DropdownMenuItem
                                        v-for="option in colorThemes"
                                        :key="option.id"
                                        class="justify-between"
                                        @select="setColorTheme(option.id)"
                                    >
                                        <span class="flex items-center gap-2.5">
                                            <span class="flex items-center -space-x-1" aria-hidden="true">
                                                <span
                                                    class="size-3 rounded-full ring-1 ring-border"
                                                    :style="{ backgroundColor: option[theme].primary }"
                                                />
                                                <span
                                                    class="size-3 rounded-full ring-1 ring-border"
                                                    :style="{ backgroundColor: option[theme].spark }"
                                                />
                                            </span>
                                            <span
                                                :class="colorTheme === option.id ? 'font-semibold text-foreground' : ''"
                                            >
                                                {{ option.name }}
                                            </span>
                                        </span>
                                        <Check v-if="colorTheme === option.id" class="size-3.5 text-primary" />
                                    </DropdownMenuItem>
                                </DropdownMenuGroup>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem as-child>
                                    <Link href="/settings">
                                        <Settings />
                                        All appearance settings
                                    </Link>
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>

                        <Button
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            :aria-label="theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'"
                            @click="toggleTheme"
                        >
                            <Transition name="icon-swap" mode="out-in">
                                <Sun v-if="theme === 'dark'" key="sun" />
                                <Moon v-else key="moon" />
                            </Transition>
                        </Button>

                        <Button as-child size="sm">
                            <Link href="/decks/create">
                                <Plus />
                                <span class="hidden sm:inline">Create deck</span>
                                <span class="sm:hidden">New</span>
                            </Link>
                        </Button>

                        <DropdownMenu v-if="user">
                            <DropdownMenuTrigger as-child>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    class="gap-2 pl-1.5 pr-2.5"
                                    aria-label="Account menu"
                                >
                                    <span
                                        class="flex size-5 items-center justify-center rounded-full bg-accent-tint text-[11px] font-bold text-primary"
                                    >
                                        {{ userInitials }}
                                    </span>
                                    <span class="hidden max-w-28 truncate text-xs font-medium md:inline">
                                        {{ user.name }}
                                    </span>
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end" class="w-60">
                                <DropdownMenuLabel class="flex flex-col gap-1 font-normal">
                                    <div class="flex items-center justify-between gap-2">
                                        <span class="truncate text-sm font-semibold text-foreground">
                                            {{ user.name }}
                                        </span>
                                        <Badge
                                            :variant="user.role === 'admin' ? 'tint' : 'secondary'"
                                            class="text-[10px] uppercase"
                                        >
                                            {{ user.role }}
                                        </Badge>
                                    </div>
                                    <span class="truncate text-xs text-muted-foreground">{{ user.email }}</span>
                                </DropdownMenuLabel>
                                <DropdownMenuSeparator />
                                <DropdownMenuGroup>
                                    <DropdownMenuItem as-child>
                                        <Link href="/dashboard" prefetch>
                                            <Layers />
                                            My Decks
                                        </Link>
                                    </DropdownMenuItem>
                                    <DropdownMenuItem as-child>
                                        <Link href="/community" prefetch>
                                            <Globe />
                                            Public Library
                                        </Link>
                                    </DropdownMenuItem>
                                    <DropdownMenuItem as-child>
                                        <Link href="/analytics" prefetch>
                                            <BarChart3 />
                                            Analytics
                                        </Link>
                                    </DropdownMenuItem>
                                    <DropdownMenuItem as-child>
                                        <Link href="/settings">
                                            <User />
                                            Account &amp; Settings
                                        </Link>
                                    </DropdownMenuItem>
                                    <DropdownMenuItem v-if="user.role === 'admin'" as-child>
                                        <Link href="/admin/users" prefetch>
                                            <Shield />
                                            Admin Users
                                        </Link>
                                    </DropdownMenuItem>
                                    <DropdownMenuItem v-if="user.role === 'admin'" as-child>
                                        <Link href="/admin/audit-logs" prefetch>
                                            <History />
                                            Audit Log
                                        </Link>
                                    </DropdownMenuItem>
                                    <DropdownMenuItem v-if="user.role === 'admin'" as-child>
                                        <Link href="/admin/ai-settings" prefetch>
                                            <Sparkles />
                                            AI Configuration
                                        </Link>
                                    </DropdownMenuItem>
                                </DropdownMenuGroup>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem variant="destructive" @select="logout">
                                    <LogOut />
                                    Sign out
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                </div>
            </header>
        </Transition>

        <main class="flex min-h-0 flex-1 flex-col overflow-x-clip">
            <Transition :name="pageTransitionName" mode="out-in" appear>
                <div
                    :key="pageKey"
                    :class="
                        props.immersive
                            ? 'flex min-h-0 flex-1 flex-col'
                            : props.fullWidth
                              ? 'mx-auto w-full flex-1 px-3 py-4 sm:px-6 sm:py-5'
                              : 'mx-auto w-full max-w-7xl flex-1 px-3 py-4 sm:px-6 sm:py-5'
                    "
                >
                    <slot />
                </div>
            </Transition>
        </main>

        <ToastViewport />
    </div>
</template>
