<script setup lang="ts">
import { Head, router, useForm } from '@inertiajs/vue3';
import {
    Check,
    CheckCircle2,
    Cloud,
    Eye,
    EyeOff,
    KeyRound,
    Layers,
    Loader2,
    Monitor,
    Moon,
    Palette,
    RefreshCw,
    Server,
    Sparkles,
    Sun,
    Trash2,
    XCircle,
} from '@/components/icons';
import { computed, onBeforeUnmount, ref, watch } from 'vue';

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { type ThemeMode, useTheme } from '@/composables/useTheme';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import type { AiProvider, GoogleAiModel, OllamaModel, ProviderProbeStatus, TokenCacheStats } from '@/types/gabay';

const props = defineProps<{
    ai_provider: AiProvider;
    ollama_base_url: string;
    default_model: string;
    google_ai_default_model: string;
    has_saved_google_api_key: boolean;
    has_env_google_api_key: boolean;
    google_api_key_preview: string | null;
    token_cache_stats: TokenCacheStats;
    provider_status?: ProviderProbeStatus;
}>();

const OLLAMA_URL_PLACEHOLDER = 'http://localhost:11434';

const { theme, themeMode, colorTheme, colorThemes, setThemeMode, setColorTheme } = useTheme();
const { notifyApiError } = useToast();

const themeModeOptions: Array<{
    value: ThemeMode;
    label: string;
    icon: typeof Moon;
}> = [
    { value: 'dark', label: 'Dark', icon: Moon },
    { value: 'light', label: 'Light', icon: Sun },
    { value: 'system', label: 'System', icon: Monitor },
];

const activeTab = ref<AiProvider>(props.ai_provider);
const showApiKey = ref(false);

const form = useForm<{
    ai_provider: AiProvider;
    ollama_base_url: string;
    default_model: string;
    google_ai_default_model: string;
    google_ai_api_key: string;
    clear_google_api_key: boolean;
}>({
    ai_provider: props.ai_provider,
    ollama_base_url: props.ollama_base_url,
    default_model: props.default_model,
    google_ai_default_model: props.google_ai_default_model,
    google_ai_api_key: '',
    clear_google_api_key: false,
});

const ollamaChecked = ref(props.provider_status?.ollama_checked ?? false);
const isOllamaConnected = ref(props.provider_status?.connected ?? false);
const installedModels = ref<OllamaModel[]>(props.provider_status?.models ?? []);
const ollamaError = ref<string | null>(props.provider_status?.connection_error ?? null);
const testingOllama = ref(false);

const googleChecked = ref(props.provider_status?.google_checked ?? false);
const isGoogleConnected = ref(props.provider_status?.google_connected ?? false);
const googleModels = ref<GoogleAiModel[]>(props.provider_status?.google_models ?? []);
const googleError = ref<string | null>(props.provider_status?.google_connection_error ?? null);
const testingGoogle = ref(false);
const clearingCache = ref(false);

let hasManualOllamaProbe = false;
let hasManualGoogleProbe = false;
let ollamaAbortController: AbortController | null = null;
let googleAbortController: AbortController | null = null;
let lastNotifiedStatusRef: unknown = null;

const probingInitialOllama = computed(() => props.provider_status === undefined && props.ai_provider === 'ollama');
const probingInitialGoogle = computed(
    () => props.provider_status === undefined && props.ai_provider === 'google_ai_studio',
);

const hasEffectiveGoogleKey = computed(
    () =>
        Boolean(form.google_ai_api_key.trim()) ||
        (props.has_saved_google_api_key && !form.clear_google_api_key) ||
        props.has_env_google_api_key,
);

watch(
    () => props.provider_status,
    (status) => {
        if (!status) return;
        const shouldNotify = status !== lastNotifiedStatusRef;
        lastNotifiedStatusRef = status;

        if (!hasManualOllamaProbe && status.ollama_checked) {
            ollamaChecked.value = true;
            isOllamaConnected.value = status.connected;
            installedModels.value = Array.isArray(status.models) ? status.models : [];
            ollamaError.value = status.connection_error;
            if (shouldNotify && !status.connected && status.connection_error) {
                notifyApiError(status.connection_error, {
                    fallbackTitle: 'Ollama connection error',
                    key: 'settings-ollama-probe',
                });
            }
        }
        if (!hasManualGoogleProbe && status.google_checked) {
            googleChecked.value = true;
            isGoogleConnected.value = status.google_connected;
            googleModels.value = Array.isArray(status.google_models) ? status.google_models : [];
            googleError.value = status.google_connection_error;
            if (
                shouldNotify &&
                !status.google_connected &&
                status.google_connection_error &&
                hasEffectiveGoogleKey.value
            ) {
                notifyApiError(status.google_connection_error, {
                    fallbackTitle: 'Google AI Studio error',
                    key: 'settings-google-probe',
                });
            }
        }
    },
    { immediate: true },
);

const ollamaModelOptions = computed(() => {
    const names = installedModels.value.map((model) => model.name);
    if (form.default_model.trim() && !names.includes(form.default_model.trim())) {
        return [{ name: form.default_model.trim(), size: 0, modified_at: '' }, ...installedModels.value];
    }
    return installedModels.value;
});

const googleModelOptions = computed(() => {
    const names = googleModels.value.map((model) => model.name);
    if (form.google_ai_default_model.trim() && !names.includes(form.google_ai_default_model.trim())) {
        return [
            {
                name: form.google_ai_default_model.trim(),
                display_name: form.google_ai_default_model.trim(),
                description: '',
                input_token_limit: 0,
                output_token_limit: 0,
            },
            ...googleModels.value,
        ];
    }
    return googleModels.value;
});

function selectDefaultProvider(provider: AiProvider): void {
    form.ai_provider = provider;
    activeTab.value = provider;
    maybeProbeProvider(provider);
}

function handleTabChange(value: string | number): void {
    const provider = String(value) as AiProvider;
    activeTab.value = provider;
    maybeProbeProvider(provider);
}

function maybeProbeProvider(provider: AiProvider): void {
    if (provider === 'ollama' && !ollamaChecked.value && !testingOllama.value && !probingInitialOllama.value) {
        void testOllamaConnection();
    } else if (
        provider === 'google_ai_studio' &&
        !googleChecked.value &&
        !testingGoogle.value &&
        !probingInitialGoogle.value
    ) {
        if (hasEffectiveGoogleKey.value) {
            void testGoogleConnection();
        }
    }
}

async function testOllamaConnection(): Promise<void> {
    hasManualOllamaProbe = true;
    ollamaAbortController?.abort();
    const controller = new AbortController();
    ollamaAbortController = controller;
    testingOllama.value = true;
    ollamaError.value = null;

    try {
        const params = new URLSearchParams({ base_url: form.ollama_base_url });
        const response = await fetch(`/settings/ollama-models?${params.toString()}`, {
            headers: { Accept: 'application/json' },
            signal: controller.signal,
        });

        if (!response.ok) {
            ollamaChecked.value = true;
            isOllamaConnected.value = false;
            installedModels.value = [];
            ollamaError.value = await extractResponseErrorMessage(
                response,
                'Failed to query the local Ollama health endpoint.',
            );
            notifyApiError(ollamaError.value, {
                fallbackTitle: 'Ollama connection error',
                key: 'settings-ollama-probe',
            });
            return;
        }

        const payload = (await response.json()) as {
            connected: boolean;
            models?: OllamaModel[];
            error: string | null;
        };
        if (controller.signal.aborted) {
            return;
        }

        const models = Array.isArray(payload.models) ? payload.models : [];
        ollamaChecked.value = true;
        isOllamaConnected.value = payload.connected;
        installedModels.value = models;
        ollamaError.value = payload.error;

        if (!payload.connected && payload.error) {
            notifyApiError(payload.error, {
                fallbackTitle: 'Ollama connection error',
                key: 'settings-ollama-probe',
            });
        } else if (payload.connected && models.length > 0 && !models.some((m) => m.name === form.default_model)) {
            form.default_model = models[0].name;
        }
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') {
            return;
        }
        ollamaChecked.value = true;
        isOllamaConnected.value = false;
        ollamaError.value = parseUnknownErrorMessage(err, 'Failed to query the local Ollama health endpoint.');
        notifyApiError(ollamaError.value, {
            fallbackTitle: 'Ollama connection error',
            key: 'settings-ollama-probe',
        });
    } finally {
        if (ollamaAbortController === controller) {
            ollamaAbortController = null;
            testingOllama.value = false;
        }
    }
}

async function testGoogleConnection(): Promise<void> {
    hasManualGoogleProbe = true;
    googleAbortController?.abort();
    const controller = new AbortController();
    googleAbortController = controller;
    testingGoogle.value = true;
    googleError.value = null;

    try {
        const response = await fetch('/settings/google-ai-models', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
            signal: controller.signal,
            body: JSON.stringify({
                api_key: form.google_ai_api_key.trim() || null,
            }),
        });

        if (!response.ok) {
            googleChecked.value = true;
            isGoogleConnected.value = false;
            googleModels.value = [];
            googleError.value = await extractResponseErrorMessage(
                response,
                'Failed to query the Google AI Studio health endpoint.',
            );
            notifyApiError(googleError.value, {
                fallbackTitle: 'Google AI Studio error',
                key: 'settings-google-probe',
            });
            return;
        }

        const payload = (await response.json()) as {
            connected: boolean;
            models?: GoogleAiModel[];
            error: string | null;
        };
        if (controller.signal.aborted) {
            return;
        }

        const models = Array.isArray(payload.models) ? payload.models : [];
        googleChecked.value = true;
        isGoogleConnected.value = payload.connected;
        googleModels.value = models;
        googleError.value = payload.error;

        if (!payload.connected && payload.error) {
            notifyApiError(payload.error, {
                fallbackTitle: 'Google AI Studio error',
                key: 'settings-google-probe',
            });
        } else if (
            payload.connected &&
            models.length > 0 &&
            !models.some((m) => m.name === form.google_ai_default_model)
        ) {
            const preferred =
                models.find((m) => m.name === 'gemini-2.5-flash') ??
                models.find((m) => m.name.includes('flash')) ??
                models[0];
            form.google_ai_default_model = preferred.name;
        }
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') {
            return;
        }
        googleChecked.value = true;
        isGoogleConnected.value = false;
        googleError.value = parseUnknownErrorMessage(err, 'Failed to query the Google AI Studio health endpoint.');
        notifyApiError(googleError.value, {
            fallbackTitle: 'Google AI Studio error',
            key: 'settings-google-probe',
        });
    } finally {
        if (googleAbortController === controller) {
            googleAbortController = null;
            testingGoogle.value = false;
        }
    }
}

onBeforeUnmount(() => {
    ollamaAbortController?.abort();
    ollamaAbortController = null;
    googleAbortController?.abort();
    googleAbortController = null;
});

function handleApiKeyInput(): void {
    if (form.google_ai_api_key.trim().length > 0) {
        form.clear_google_api_key = false;
    }
}

function markClearSavedKey(): void {
    form.google_ai_api_key = '';
    form.clear_google_api_key = true;
}

function formatGigabytes(bytes: number): string {
    if (!bytes) return '';
    return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
}

const totalCachedEntries = computed(
    () => props.token_cache_stats.explanation_entries + props.token_cache_stats.chunk_entries,
);
const totalCacheHits = computed(() => props.token_cache_stats.explanation_hits + props.token_cache_stats.chunk_hits);

function saveSettings(): void {
    form.put('/settings', {
        preserveScroll: true,
        onSuccess: () => {
            form.google_ai_api_key = '';
            form.clear_google_api_key = false;
            showApiKey.value = false;
        },
    });
}

function clearAiCache(): void {
    if (clearingCache.value || totalCachedEntries.value === 0) return;

    clearingCache.value = true;
    router.delete('/settings/ai-cache', {
        preserveScroll: true,
        onFinish: () => {
            clearingCache.value = false;
        },
    });
}
</script>

<template>
    <Head title="Settings" />
    <div class="mx-auto max-w-3xl space-y-8">
        <div>
            <h1 class="text-2xl font-bold tracking-tight text-foreground">Settings</h1>
            <p class="mt-0.5 text-sm text-muted-foreground">
                Customize your workspace theme and configure local Ollama or Google AI Studio for flashcard and quiz
                generation.
            </p>
        </div>

        <!-- Appearance & Color Theme Section -->
        <Card class="gap-5 py-6 shadow-xs">
            <CardHeader class="px-4 pb-0 sm:px-6">
                <div class="flex items-start justify-between gap-3">
                    <div>
                        <CardTitle class="flex items-center gap-2 text-base">
                            <Palette class="size-4 text-primary" />
                            Appearance
                        </CardTitle>
                        <CardDescription class="mt-1 text-xs">
                            Choose dark or light display mode and pick a color theme. Changes apply immediately on this
                            device.
                        </CardDescription>
                    </div>
                    <Badge variant="tint" class="shrink-0 text-[11px]">Auto-saved</Badge>
                </div>
            </CardHeader>

            <CardContent class="flex flex-col gap-5 px-4 sm:px-6">
                <div class="flex flex-col gap-2">
                    <Label>Display mode</Label>
                    <div class="grid grid-cols-3 gap-2 rounded-xl border border-border bg-secondary/50 p-1">
                        <button
                            v-for="mode in themeModeOptions"
                            :key="mode.value"
                            type="button"
                            class="inline-flex items-center justify-center gap-2 rounded-lg px-3 py-2 text-xs font-medium transition-all duration-150"
                            :class="
                                themeMode === mode.value
                                    ? 'bg-primary text-primary-foreground shadow-xs'
                                    : 'text-muted-foreground hover:bg-card/70 hover:text-foreground'
                            "
                            :aria-pressed="themeMode === mode.value"
                            @click="setThemeMode(mode.value)"
                        >
                            <component :is="mode.icon" class="size-3.5" />
                            <span>{{ mode.label }}</span>
                        </button>
                    </div>
                </div>

                <div class="flex flex-col gap-2">
                    <Label>Color theme</Label>
                    <div class="grid grid-cols-2 gap-2.5 sm:gap-3 lg:grid-cols-3">
                        <button
                            v-for="option in colorThemes"
                            :key="option.id"
                            type="button"
                            class="group flex flex-col gap-3 rounded-xl border p-3 text-left transition-all duration-150 active:scale-[0.99]"
                            :class="
                                colorTheme === option.id
                                    ? 'border-primary bg-accent-tint/50 ring-2 ring-primary/25 shadow-xs'
                                    : 'border-border bg-card hover:border-foreground/40'
                            "
                            :aria-pressed="colorTheme === option.id"
                            @click="setColorTheme(option.id)"
                        >
                            <!-- Miniature Neutral + Colorful Canvas Preview -->
                            <div
                                class="flex h-14 w-full flex-col justify-between rounded-lg border p-2.5 transition-transform duration-150 group-hover:scale-[1.01]"
                                :style="{
                                    backgroundColor: option[theme].bg,
                                    borderColor: option[theme].border,
                                }"
                                aria-hidden="true"
                            >
                                <div class="flex items-center justify-between gap-2">
                                    <span
                                        class="h-2 w-12 rounded-full"
                                        :style="{ backgroundColor: option[theme].card }"
                                    />
                                    <span
                                        class="size-2.5 rotate-45 rounded-[2px]"
                                        :style="{ backgroundColor: option[theme].spark }"
                                    />
                                </div>
                                <div class="flex items-center gap-1.5">
                                    <span
                                        class="h-2.5 flex-1 rounded-full"
                                        :style="{ backgroundColor: option[theme].primary }"
                                    />
                                    <span
                                        class="h-2.5 w-6 rounded-full"
                                        :style="{ backgroundColor: option[theme].spark }"
                                    />
                                    <span
                                        class="h-2.5 w-5 rounded-full"
                                        :style="{ backgroundColor: option[theme].success }"
                                    />
                                </div>
                            </div>

                            <div class="flex items-start justify-between gap-2">
                                <div class="min-w-0">
                                    <p class="text-sm font-semibold text-foreground">{{ option.name }}</p>
                                    <p class="mt-0.5 line-clamp-1 text-xs text-muted-foreground">
                                        {{ option.tagline }}
                                    </p>
                                </div>
                                <span
                                    v-if="colorTheme === option.id"
                                    class="mt-0.5 inline-flex size-5 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground"
                                >
                                    <Check class="size-3" />
                                </span>
                            </div>
                        </button>
                    </div>
                </div>
            </CardContent>
        </Card>

        <form class="flex flex-col gap-5" @submit.prevent="saveSettings">
            <div class="flex flex-col gap-0.5">
                <h2 class="text-lg font-semibold tracking-tight text-foreground">AI provider</h2>
                <p class="text-xs text-muted-foreground">
                    Select your default generation backend and configure model credentials.
                </p>
            </div>

            <!-- Default Provider Selector -->
            <div class="flex flex-col gap-2">
                <Label>Default AI Provider</Label>
                <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <button
                        type="button"
                        class="flex flex-col items-start gap-1.5 rounded-xl border p-4 text-left transition-all duration-150 active:scale-[0.99]"
                        :class="
                            form.ai_provider === 'ollama'
                                ? 'border-primary bg-accent-tint/50 shadow-xs'
                                : 'border-border bg-card hover:border-foreground/50'
                        "
                        @click="selectDefaultProvider('ollama')"
                    >
                        <div class="flex w-full items-center justify-between gap-2">
                            <span class="inline-flex items-center gap-2 text-sm font-semibold text-foreground">
                                <Server class="size-4 text-primary" />
                                Ollama (Local)
                            </span>
                            <Badge v-if="form.ai_provider === 'ollama'" variant="default" class="text-[11px]">
                                Default
                            </Badge>
                        </div>
                        <p class="text-xs leading-relaxed text-muted-foreground">
                            Run models privately on your own machine with zero API costs.
                        </p>
                    </button>

                    <button
                        type="button"
                        class="flex flex-col items-start gap-1.5 rounded-xl border p-4 text-left transition-all duration-150 active:scale-[0.99]"
                        :class="
                            form.ai_provider === 'google_ai_studio'
                                ? 'border-primary bg-accent-tint/50 shadow-xs'
                                : 'border-border bg-card hover:border-foreground/50'
                        "
                        @click="selectDefaultProvider('google_ai_studio')"
                    >
                        <div class="flex w-full items-center justify-between gap-2">
                            <span class="inline-flex items-center gap-2 text-sm font-semibold text-foreground">
                                <Cloud class="size-4 text-primary" />
                                Google AI Studio
                            </span>
                            <Badge v-if="form.ai_provider === 'google_ai_studio'" variant="default" class="text-[11px]">
                                Default
                            </Badge>
                        </div>
                        <p class="text-xs leading-relaxed text-muted-foreground">
                            Fast Gemini API generation with structured JSON output and SSE streaming.
                        </p>
                    </button>
                </div>
            </div>

            <!-- Provider Settings Tabs -->
            <Card class="gap-5 py-6 shadow-xs">
                <CardContent class="flex flex-col gap-5 px-4 sm:px-6">
                    <Tabs :model-value="activeTab" @update:model-value="handleTabChange">
                        <TabsList class="grid w-full grid-cols-2">
                            <TabsTrigger value="ollama" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                                <Server />
                                Ollama (Local)
                            </TabsTrigger>
                            <TabsTrigger value="google_ai_studio" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                                <Cloud />
                                Google AI Studio
                            </TabsTrigger>
                        </TabsList>

                        <!-- Ollama Configuration -->
                        <TabsContent value="ollama" class="mt-5 flex flex-col gap-5">
                            <Alert
                                :variant="!ollamaChecked ? 'default' : isOllamaConnected ? 'success' : 'destructive'"
                                class="flex flex-col justify-between gap-3 sm:flex-row sm:items-center"
                            >
                                <div class="flex items-start gap-2.5">
                                    <CheckCircle2
                                        v-if="ollamaChecked && isOllamaConnected"
                                        animate-on-mount
                                        class="mt-0.5 size-4 shrink-0"
                                    />
                                    <XCircle
                                        v-else-if="ollamaChecked"
                                        animate-on-mount
                                        class="mt-0.5 size-4 shrink-0"
                                    />
                                    <Server v-else class="mt-0.5 size-4 shrink-0" />
                                    <div>
                                        <AlertTitle>
                                            {{
                                                !ollamaChecked
                                                    ? 'Ollama Connection Not Checked'
                                                    : isOllamaConnected
                                                      ? 'Connected to Ollama'
                                                      : 'Ollama Offline or Unreachable'
                                            }}
                                        </AlertTitle>
                                        <AlertDescription v-if="ollamaChecked && isOllamaConnected">
                                            {{ installedModels.length }} local model{{
                                                installedModels.length === 1 ? '' : 's'
                                            }}
                                            available.
                                        </AlertDescription>
                                        <AlertDescription v-else-if="ollamaChecked">
                                            {{ ollamaError ?? 'Run `ollama serve` locally and test again.' }}
                                        </AlertDescription>
                                        <AlertDescription v-else>
                                            Test your local Ollama server to list installed models.
                                        </AlertDescription>
                                    </div>
                                </div>

                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    :disabled="testingOllama || probingInitialOllama"
                                    class="w-full shrink-0 bg-card sm:w-auto"
                                    @click="testOllamaConnection"
                                >
                                    <RefreshCw :class="testingOllama || probingInitialOllama ? 'animate-spin' : ''" />
                                    {{ testingOllama || probingInitialOllama ? 'Testing…' : 'Test Connection' }}
                                </Button>
                            </Alert>

                            <div class="flex flex-col gap-1.5">
                                <Label for="ollama_base_url">Ollama Base URL</Label>
                                <Input
                                    id="ollama_base_url"
                                    v-model="form.ollama_base_url"
                                    type="url"
                                    required
                                    :aria-invalid="Boolean(form.errors.ollama_base_url)"
                                    :placeholder="OLLAMA_URL_PLACEHOLDER"
                                />
                                <p v-if="form.errors.ollama_base_url" class="text-xs text-destructive">
                                    {{ form.errors.ollama_base_url }}
                                </p>
                            </div>

                            <div class="flex flex-col gap-1.5">
                                <Label for="default_model">Default Ollama Model</Label>
                                <Select v-if="installedModels.length > 0" v-model="form.default_model">
                                    <SelectTrigger id="default_model" class="w-full">
                                        <SelectValue placeholder="Choose a default model" />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectGroup>
                                            <SelectItem
                                                v-for="model in ollamaModelOptions"
                                                :key="model.name"
                                                :value="model.name"
                                            >
                                                {{ model.name }}
                                                {{ model.size ? `(${formatGigabytes(model.size)})` : '' }}
                                            </SelectItem>
                                        </SelectGroup>
                                    </SelectContent>
                                </Select>
                                <Input
                                    v-else
                                    id="default_model"
                                    v-model="form.default_model"
                                    type="text"
                                    required
                                    :aria-invalid="Boolean(form.errors.default_model)"
                                    placeholder="llama3.2"
                                />
                                <p class="text-xs text-muted-foreground">
                                    Recommended 4B–8B local models for structured JSON output:
                                    <code
                                        class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                    >
                                        llama3.2
                                    </code>
                                    ,
                                    <code
                                        class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                    >
                                        qwen2.5:7b
                                    </code>
                                    , or
                                    <code
                                        class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                    >
                                        gemma3:4b
                                    </code>
                                    .
                                </p>
                                <p v-if="form.errors.default_model" class="text-xs text-destructive">
                                    {{ form.errors.default_model }}
                                </p>
                            </div>
                        </TabsContent>

                        <!-- Google AI Studio Configuration -->
                        <TabsContent value="google_ai_studio" class="mt-5 flex flex-col gap-5">
                            <Alert
                                :variant="!googleChecked ? 'default' : isGoogleConnected ? 'success' : 'destructive'"
                                class="flex flex-col justify-between gap-3 sm:flex-row sm:items-center"
                            >
                                <div class="flex items-start gap-2.5">
                                    <CheckCircle2
                                        v-if="googleChecked && isGoogleConnected"
                                        animate-on-mount
                                        class="mt-0.5 size-4 shrink-0"
                                    />
                                    <XCircle
                                        v-else-if="googleChecked"
                                        animate-on-mount
                                        class="mt-0.5 size-4 shrink-0"
                                    />
                                    <Cloud v-else class="mt-0.5 size-4 shrink-0" />
                                    <div>
                                        <AlertTitle>
                                            {{
                                                !googleChecked
                                                    ? hasEffectiveGoogleKey
                                                        ? 'Google AI Studio Key Configured'
                                                        : 'Google AI Studio API Key Needed'
                                                    : isGoogleConnected
                                                      ? 'Connected to Google AI Studio'
                                                      : 'Google AI Studio Unavailable'
                                            }}
                                        </AlertTitle>
                                        <AlertDescription v-if="googleChecked && isGoogleConnected">
                                            {{ googleModels.length }} Gemini model{{
                                                googleModels.length === 1 ? '' : 's'
                                            }}
                                            available for content generation.
                                        </AlertDescription>
                                        <AlertDescription v-else-if="googleChecked">
                                            {{ googleError ?? 'Verify your Google AI Studio API key and try again.' }}
                                        </AlertDescription>
                                        <AlertDescription v-else>
                                            {{
                                                hasEffectiveGoogleKey
                                                    ? 'Click Test Connection to verify your API key and load available Gemini models.'
                                                    : 'Enter a Google AI Studio API key below or set GOOGLE_AI_STUDIO_API_KEY in .env.'
                                            }}
                                        </AlertDescription>
                                    </div>
                                </div>

                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    :disabled="testingGoogle || probingInitialGoogle"
                                    class="w-full shrink-0 bg-card sm:w-auto"
                                    @click="testGoogleConnection"
                                >
                                    <RefreshCw :class="testingGoogle || probingInitialGoogle ? 'animate-spin' : ''" />
                                    {{ testingGoogle || probingInitialGoogle ? 'Testing…' : 'Test Connection' }}
                                </Button>
                            </Alert>

                            <div class="flex flex-col gap-1.5">
                                <div class="flex flex-wrap items-center justify-between gap-2">
                                    <Label for="google_ai_api_key">Google AI Studio API Key</Label>
                                    <div class="flex flex-wrap items-center gap-2">
                                        <Badge
                                            v-if="props.has_saved_google_api_key && !form.clear_google_api_key"
                                            variant="secondary"
                                            class="font-mono text-[11px]"
                                        >
                                            <KeyRound class="size-3" />
                                            Saved ({{ props.google_api_key_preview }})
                                        </Badge>
                                        <Badge
                                            v-else-if="props.has_env_google_api_key"
                                            variant="secondary"
                                            class="font-mono text-[11px]"
                                        >
                                            <KeyRound class="size-3" />
                                            From .env ({{ props.google_api_key_preview }})
                                        </Badge>
                                        <Button
                                            v-if="props.has_saved_google_api_key && !form.clear_google_api_key"
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            class="h-6 text-destructive hover:text-destructive"
                                            @click="markClearSavedKey"
                                        >
                                            <Trash2 class="size-3" />
                                            Clear
                                        </Button>
                                    </div>
                                </div>

                                <div class="relative flex items-center">
                                    <Input
                                        id="google_ai_api_key"
                                        v-model="form.google_ai_api_key"
                                        :type="showApiKey ? 'text' : 'password'"
                                        autocomplete="off"
                                        class="pr-10 font-mono text-sm"
                                        :aria-invalid="Boolean(form.errors.google_ai_api_key)"
                                        :placeholder="
                                            props.has_saved_google_api_key && !form.clear_google_api_key
                                                ? 'Leave blank to keep saved API key'
                                                : props.has_env_google_api_key
                                                  ? 'Leave blank to use .env API key'
                                                  : 'AIza...'
                                        "
                                        @input="handleApiKeyInput"
                                    />
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon-xs"
                                        class="absolute right-1.5"
                                        :aria-label="showApiKey ? 'Hide API key' : 'Show API key'"
                                        @click="showApiKey = !showApiKey"
                                    >
                                        <Transition name="icon-swap" mode="out-in">
                                            <EyeOff v-if="showApiKey" key="hide-key" />
                                            <Eye v-else key="show-key" />
                                        </Transition>
                                    </Button>
                                </div>

                                <p v-if="form.clear_google_api_key" class="text-xs text-warning">
                                    Saved API key will be removed when you click Save Settings.
                                </p>
                                <p v-else class="text-xs text-muted-foreground">
                                    Stored encrypted in your database using Laravel's
                                    <code
                                        class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                    >
                                        APP_KEY
                                    </code>
                                    . You can also set
                                    <code
                                        class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                    >
                                        GOOGLE_AI_STUDIO_API_KEY
                                    </code>
                                    in
                                    <code
                                        class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                    >
                                        .env
                                    </code>
                                    .
                                </p>
                                <p v-if="form.errors.google_ai_api_key" class="text-xs text-destructive">
                                    {{ form.errors.google_ai_api_key }}
                                </p>
                            </div>

                            <div class="flex flex-col gap-1.5">
                                <Label for="google_ai_default_model">Default Google AI Studio Model</Label>
                                <Select v-if="googleModels.length > 0" v-model="form.google_ai_default_model">
                                    <SelectTrigger id="google_ai_default_model" class="w-full">
                                        <SelectValue placeholder="Choose a Gemini model" />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectGroup>
                                            <SelectItem
                                                v-for="model in googleModelOptions"
                                                :key="model.name"
                                                :value="model.name"
                                            >
                                                {{ model.display_name }}
                                                <span
                                                    v-if="model.display_name !== model.name"
                                                    class="text-muted-foreground"
                                                >
                                                    ({{ model.name }})
                                                </span>
                                            </SelectItem>
                                        </SelectGroup>
                                    </SelectContent>
                                </Select>
                                <Input
                                    v-else
                                    id="google_ai_default_model"
                                    v-model="form.google_ai_default_model"
                                    type="text"
                                    required
                                    :aria-invalid="Boolean(form.errors.google_ai_default_model)"
                                    placeholder="gemini-2.5-flash"
                                />
                                <p class="text-xs text-muted-foreground">
                                    Recommended Gemini models:
                                    <code
                                        class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                    >
                                        gemini-2.5-flash
                                    </code>
                                    ,
                                    <code
                                        class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                    >
                                        gemini-2.5-flash-lite
                                    </code>
                                    , or
                                    <code
                                        class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                    >
                                        gemini-2.5-pro
                                    </code>
                                    .
                                </p>
                                <p v-if="form.errors.google_ai_default_model" class="text-xs text-destructive">
                                    {{ form.errors.google_ai_default_model }}
                                </p>
                            </div>
                        </TabsContent>
                    </Tabs>
                </CardContent>

                <CardFooter class="justify-end border-t border-border px-4 pt-4 sm:px-6">
                    <Button type="submit" class="w-full sm:w-auto" :disabled="form.processing">
                        <Loader2 v-if="form.processing" class="animate-spin" />
                        {{ form.processing ? 'Saving…' : 'Save Settings' }}
                    </Button>
                </CardFooter>
            </Card>
        </form>

        <!-- Token Optimization & Cache Section -->
        <Card class="gap-5 py-6 shadow-xs">
            <CardHeader class="px-4 pb-0 sm:px-6">
                <div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
                    <div>
                        <CardTitle class="flex items-center gap-2 text-base">
                            <Sparkles class="size-4 text-brand-spark" />
                            Token Optimization &amp; Cache
                        </CardTitle>
                        <CardDescription class="mt-1 text-xs">
                            GabayAI saves tokens automatically using database caches, strict JSON outputs, compact
                            prompts, and reduced Gemini thinking overhead.
                        </CardDescription>
                    </div>
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        class="w-full shrink-0 sm:w-auto"
                        :disabled="clearingCache || totalCachedEntries === 0"
                        @click="clearAiCache"
                    >
                        <Loader2 v-if="clearingCache" class="animate-spin" />
                        <Trash2 v-else />
                        {{ clearingCache ? 'Clearing…' : 'Clear AI Cache' }}
                    </Button>
                </div>
            </CardHeader>

            <CardContent class="flex flex-col gap-4 px-4 sm:px-6">
                <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
                    <div class="rounded-lg border border-border bg-muted/35 p-3">
                        <p class="text-[11px] font-medium text-muted-foreground">Cached Explanations</p>
                        <p class="mt-1 font-mono text-lg font-semibold text-foreground">
                            {{ props.token_cache_stats.explanation_entries }}
                        </p>
                    </div>
                    <div class="rounded-lg border border-border bg-muted/35 p-3">
                        <p class="text-[11px] font-medium text-muted-foreground">Cached Study Chunks</p>
                        <p class="mt-1 font-mono text-lg font-semibold text-foreground">
                            {{ props.token_cache_stats.chunk_entries }}
                        </p>
                    </div>
                    <div class="rounded-lg border border-border bg-muted/35 p-3">
                        <p class="text-[11px] font-medium text-muted-foreground">Total Cache Hits</p>
                        <p class="mt-1 font-mono text-lg font-semibold text-foreground">
                            {{ totalCacheHits }}
                        </p>
                    </div>
                    <div class="rounded-lg border border-border bg-muted/35 p-3">
                        <p class="text-[11px] font-medium text-muted-foreground">Est. Tokens Saved</p>
                        <p class="mt-1 font-mono text-lg font-semibold text-primary">
                            {{ props.token_cache_stats.estimated_tokens_saved.toLocaleString() }}
                        </p>
                    </div>
                </div>

                <div class="flex flex-wrap items-center gap-1.5">
                    <Badge variant="secondary" class="gap-1 text-[11px] font-normal">
                        <Layers class="size-3" />
                        Database Explanation Cache
                    </Badge>
                    <Badge variant="secondary" class="text-[11px] font-normal">Study Chunk Cache</Badge>
                    <Badge variant="secondary" class="text-[11px] font-normal">Strict JSON Explanations</Badge>
                    <Badge variant="secondary" class="text-[11px] font-normal">Minimal Gemini Thinking</Badge>
                    <Badge variant="secondary" class="text-[11px] font-normal">Compact Prompts &amp; Parsing</Badge>
                </div>
            </CardContent>
        </Card>
    </div>
</template>
