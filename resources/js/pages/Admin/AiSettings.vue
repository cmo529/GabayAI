<script setup lang="ts">
import { Head, router, useForm } from '@inertiajs/vue3';
import {
    CheckCircle2,
    Cloud,
    Eye,
    EyeOff,
    KeyRound,
    Layers,
    Loader2,
    Plug,
    RefreshCw,
    Server,
    Sparkles,
    Trash2,
    XCircle,
} from '@/components/icons';
import { computed, onBeforeUnmount, ref, watch } from 'vue';

import AdminNav from '@/components/AdminNav.vue';

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import type {
    AiProvider,
    GoogleAiModel,
    OllamaModel,
    OpenAiModel,
    ProviderProbeStatus,
    TokenCacheStats,
} from '@/types/gabay';

const props = defineProps<{
    ai_provider: AiProvider;
    ollama_base_url: string;
    default_model: string;
    ollama_tutor_model: string;
    google_ai_default_model: string;
    google_ai_tutor_model: string;
    has_saved_google_api_key: boolean;
    has_env_google_api_key: boolean;
    google_api_key_preview: string | null;
    openai_base_url: string;
    openai_default_model: string;
    openai_tutor_model: string;
    has_saved_openai_api_key: boolean;
    has_env_openai_api_key: boolean;
    openai_api_key_preview: string | null;
    token_cache_stats: TokenCacheStats;
    provider_status?: ProviderProbeStatus;
}>();

const OLLAMA_URL_PLACEHOLDER = 'http://localhost:11434';
const OPENAI_URL_PLACEHOLDER = 'https://api.openai.com/v1';

const OPENAI_URL_PRESETS = [
    { label: 'OpenAI', url: 'https://api.openai.com/v1', model: 'gpt-4o-mini' },
    { label: 'OpenRouter', url: 'https://openrouter.ai/api/v1', model: 'openai/gpt-4o-mini' },
    { label: 'LM Studio', url: 'http://127.0.0.1:1234/v1', model: 'local-model' },
    { label: 'vLLM', url: 'http://127.0.0.1:8000/v1', model: 'default' },
] as const;

const { notifyApiError } = useToast();

const activeTab = ref<AiProvider>(props.ai_provider);
const showApiKey = ref(false);
const showOpenAiApiKey = ref(false);

const form = useForm<{
    ai_provider: AiProvider;
    ollama_base_url: string;
    default_model: string;
    ollama_tutor_model: string;
    google_ai_default_model: string;
    google_ai_tutor_model: string;
    google_ai_api_key: string;
    clear_google_api_key: boolean;
    openai_base_url: string;
    openai_default_model: string;
    openai_tutor_model: string;
    openai_api_key: string;
    clear_openai_api_key: boolean;
}>({
    ai_provider: props.ai_provider,
    ollama_base_url: props.ollama_base_url,
    default_model: props.default_model,
    ollama_tutor_model: props.ollama_tutor_model,
    google_ai_default_model: props.google_ai_default_model,
    google_ai_tutor_model: props.google_ai_tutor_model,
    google_ai_api_key: '',
    clear_google_api_key: false,
    openai_base_url: props.openai_base_url,
    openai_default_model: props.openai_default_model,
    openai_tutor_model: props.openai_tutor_model,
    openai_api_key: '',
    clear_openai_api_key: false,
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

const openaiChecked = ref(props.provider_status?.openai_checked ?? false);
const isOpenAiConnected = ref(props.provider_status?.openai_connected ?? false);
const openaiModels = ref<OpenAiModel[]>(props.provider_status?.openai_models ?? []);
const openaiError = ref<string | null>(props.provider_status?.openai_connection_error ?? null);
const testingOpenAi = ref(false);
const clearingCache = ref(false);

let hasManualOllamaProbe = false;
let hasManualGoogleProbe = false;
let hasManualOpenAiProbe = false;
let ollamaAbortController: AbortController | null = null;
let googleAbortController: AbortController | null = null;
let openaiAbortController: AbortController | null = null;
let lastNotifiedStatusRef: unknown = null;

const probingInitialOllama = computed(() => props.provider_status === undefined && props.ai_provider === 'ollama');
const probingInitialGoogle = computed(
    () => props.provider_status === undefined && props.ai_provider === 'google_ai_studio',
);
const probingInitialOpenAi = computed(
    () => props.provider_status === undefined && props.ai_provider === 'openai_compatible',
);

const hasEffectiveGoogleKey = computed(
    () =>
        Boolean(form.google_ai_api_key.trim()) ||
        (props.has_saved_google_api_key && !form.clear_google_api_key) ||
        props.has_env_google_api_key,
);

const hasEffectiveOpenAiKey = computed(
    () =>
        Boolean(form.openai_api_key.trim()) ||
        (props.has_saved_openai_api_key && !form.clear_openai_api_key) ||
        props.has_env_openai_api_key,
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
                    key: 'admin-ollama-probe',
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
                    key: 'admin-google-probe',
                });
            }
        }
        if (!hasManualOpenAiProbe && status.openai_checked) {
            openaiChecked.value = true;
            isOpenAiConnected.value = Boolean(status.openai_connected);
            openaiModels.value = Array.isArray(status.openai_models) ? status.openai_models : [];
            openaiError.value = status.openai_connection_error ?? null;
            if (shouldNotify && !status.openai_connected && status.openai_connection_error) {
                notifyApiError(status.openai_connection_error, {
                    fallbackTitle: 'OpenAI-compatible endpoint error',
                    key: 'admin-openai-probe',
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

const openaiModelOptions = computed(() => {
    const ids = openaiModels.value.map((model) => model.id);
    if (form.openai_default_model.trim() && !ids.includes(form.openai_default_model.trim())) {
        return [{ id: form.openai_default_model.trim(), owned_by: '' }, ...openaiModels.value];
    }
    return openaiModels.value;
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
    } else if (
        provider === 'openai_compatible' &&
        !openaiChecked.value &&
        !testingOpenAi.value &&
        !probingInitialOpenAi.value &&
        form.openai_base_url.trim()
    ) {
        void testOpenAiConnection();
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
        const response = await fetch(`/admin/ai-settings/ollama-models?${params.toString()}`, {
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
                key: 'admin-ollama-probe',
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
                key: 'admin-ollama-probe',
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
            key: 'admin-ollama-probe',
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
        const response = await fetch('/admin/ai-settings/google-ai-models', {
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
                key: 'admin-google-probe',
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
                key: 'admin-google-probe',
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
            key: 'admin-google-probe',
        });
    } finally {
        if (googleAbortController === controller) {
            googleAbortController = null;
            testingGoogle.value = false;
        }
    }
}

async function testOpenAiConnection(): Promise<void> {
    hasManualOpenAiProbe = true;
    openaiAbortController?.abort();
    const controller = new AbortController();
    openaiAbortController = controller;
    testingOpenAi.value = true;
    openaiError.value = null;

    try {
        const response = await fetch('/admin/ai-settings/openai-models', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
            signal: controller.signal,
            body: JSON.stringify({
                base_url: form.openai_base_url.trim(),
                api_key: form.openai_api_key.trim() || null,
            }),
        });

        if (!response.ok) {
            openaiChecked.value = true;
            isOpenAiConnected.value = false;
            openaiModels.value = [];
            openaiError.value = await extractResponseErrorMessage(
                response,
                'Failed to query the OpenAI-compatible models endpoint.',
            );
            notifyApiError(openaiError.value, {
                fallbackTitle: 'OpenAI-compatible endpoint error',
                key: 'admin-openai-probe',
            });
            return;
        }

        const payload = (await response.json()) as {
            connected: boolean;
            models?: OpenAiModel[];
            error: string | null;
        };
        if (controller.signal.aborted) {
            return;
        }

        const models = Array.isArray(payload.models) ? payload.models : [];
        openaiChecked.value = true;
        isOpenAiConnected.value = payload.connected;
        openaiModels.value = models;
        openaiError.value = payload.error;

        if (!payload.connected && payload.error) {
            notifyApiError(payload.error, {
                fallbackTitle: 'OpenAI-compatible endpoint error',
                key: 'admin-openai-probe',
            });
        } else if (payload.connected && models.length > 0 && !models.some((m) => m.id === form.openai_default_model)) {
            form.openai_default_model = models[0].id;
        }
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') {
            return;
        }
        openaiChecked.value = true;
        isOpenAiConnected.value = false;
        openaiError.value = parseUnknownErrorMessage(err, 'Failed to query the OpenAI-compatible models endpoint.');
        notifyApiError(openaiError.value, {
            fallbackTitle: 'OpenAI-compatible endpoint error',
            key: 'admin-openai-probe',
        });
    } finally {
        if (openaiAbortController === controller) {
            openaiAbortController = null;
            testingOpenAi.value = false;
        }
    }
}

onBeforeUnmount(() => {
    ollamaAbortController?.abort();
    ollamaAbortController = null;
    googleAbortController?.abort();
    googleAbortController = null;
    openaiAbortController?.abort();
    openaiAbortController = null;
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

function handleOpenAiApiKeyInput(): void {
    if (form.openai_api_key.trim().length > 0) {
        form.clear_openai_api_key = false;
    }
}

function markClearOpenAiKey(): void {
    form.openai_api_key = '';
    form.clear_openai_api_key = true;
}

function applyOpenAiPreset(preset: { url: string; model: string }): void {
    form.openai_base_url = preset.url;
    if (!form.openai_default_model.trim() || OPENAI_URL_PRESETS.some((p) => p.model === form.openai_default_model)) {
        form.openai_default_model = preset.model;
    }
    openaiChecked.value = false;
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
    form.transform((data) => ({
        ...data,
        ollama_tutor_model: data.ollama_tutor_model.trim() || null,
        google_ai_tutor_model: data.google_ai_tutor_model.trim() || null,
        openai_base_url: data.openai_base_url.trim() || null,
        openai_default_model: data.openai_default_model.trim() || null,
        openai_tutor_model: data.openai_tutor_model.trim() || null,
    })).put('/admin/ai-settings', {
        preserveScroll: true,
        onSuccess: () => {
            form.google_ai_api_key = '';
            form.clear_google_api_key = false;
            form.openai_api_key = '';
            form.clear_openai_api_key = false;
            showApiKey.value = false;
            showOpenAiApiKey.value = false;
        },
    });
}

function clearAiCache(): void {
    if (clearingCache.value || totalCachedEntries.value === 0) return;

    clearingCache.value = true;
    router.delete('/admin/ai-settings/cache', {
        preserveScroll: true,
        onFinish: () => {
            clearingCache.value = false;
        },
    });
}
</script>

<template>
    <Head title="Admin — AI Configuration" />
    <AdminNav
        active="ai-settings"
        description="Configure the global AI provider, default models, credentials, and cache used across GabayAI."
    />

    <div class="mt-6 max-w-3xl space-y-8">
        <form class="flex flex-col gap-5" @submit.prevent="saveSettings">
            <div class="flex flex-col gap-0.5">
                <h2 class="text-lg font-semibold tracking-tight text-foreground">Global AI Provider</h2>
                <p class="text-xs text-muted-foreground">
                    Applies to deck generation, quiz explanations, and quiz summaries for all users.
                </p>
            </div>

            <!-- Global Provider Selector -->
            <div class="flex flex-col gap-2">
                <Label>Active AI Provider</Label>
                <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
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
                                Active
                            </Badge>
                        </div>
                        <p class="text-xs leading-relaxed text-muted-foreground">
                            Run models privately on the host machine with zero API costs.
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
                                Active
                            </Badge>
                        </div>
                        <p class="text-xs leading-relaxed text-muted-foreground">
                            Fast Gemini API generation with structured JSON output and SSE streaming.
                        </p>
                    </button>

                    <button
                        type="button"
                        class="flex flex-col items-start gap-1.5 rounded-xl border p-4 text-left transition-all duration-150 active:scale-[0.99]"
                        :class="
                            form.ai_provider === 'openai_compatible'
                                ? 'border-primary bg-accent-tint/50 shadow-xs'
                                : 'border-border bg-card hover:border-foreground/50'
                        "
                        @click="selectDefaultProvider('openai_compatible')"
                    >
                        <div class="flex w-full items-center justify-between gap-2">
                            <span class="inline-flex items-center gap-2 text-sm font-semibold text-foreground">
                                <Plug class="size-4 text-primary" />
                                OpenAI-Compatible
                            </span>
                            <Badge
                                v-if="form.ai_provider === 'openai_compatible'"
                                variant="default"
                                class="text-[11px]"
                            >
                                Active
                            </Badge>
                        </div>
                        <p class="text-xs leading-relaxed text-muted-foreground">
                            Connect OpenAI, OpenRouter, LM Studio, vLLM, or any Chat Completions endpoint.
                        </p>
                    </button>
                </div>
            </div>

            <!-- Provider Settings Tabs -->
            <Card class="gap-5 py-6 shadow-xs">
                <CardContent class="flex flex-col gap-5 px-4 sm:px-6">
                    <Tabs :model-value="activeTab" @update:model-value="handleTabChange">
                        <TabsList class="grid h-auto w-full grid-cols-3">
                            <TabsTrigger value="ollama" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                                <Server />
                                <span class="truncate">Ollama (Local)</span>
                            </TabsTrigger>
                            <TabsTrigger value="google_ai_studio" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                                <Cloud />
                                <span class="truncate">Google AI Studio</span>
                            </TabsTrigger>
                            <TabsTrigger value="openai_compatible" class="px-2 text-xs sm:px-2.5 sm:text-sm">
                                <Plug />
                                <span class="truncate">OpenAI-Compatible</span>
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

                            <div class="flex flex-col gap-1.5">
                                <div class="flex items-center justify-between gap-2">
                                    <Label for="ollama_tutor_model">Tutor &amp; Explanations Model (Optional)</Label>
                                    <button
                                        v-if="form.ollama_tutor_model"
                                        type="button"
                                        class="text-xs text-muted-foreground underline underline-offset-2 hover:text-foreground"
                                        @click="form.ollama_tutor_model = ''"
                                    >
                                        Reset to default
                                    </button>
                                </div>
                                <Input
                                    id="ollama_tutor_model"
                                    v-model="form.ollama_tutor_model"
                                    type="text"
                                    :aria-invalid="Boolean(form.errors.ollama_tutor_model)"
                                    :placeholder="`Leave blank to use ${form.default_model || 'default model'}`"
                                />
                                <div v-if="installedModels.length > 0" class="flex flex-wrap gap-1">
                                    <button
                                        v-for="model in installedModels.slice(0, 6)"
                                        :key="`ollama-tutor-${model.name}`"
                                        type="button"
                                        class="rounded border border-border bg-secondary/50 px-2 py-0.5 text-[11px] text-foreground hover:bg-accent"
                                        @click="form.ollama_tutor_model = model.name"
                                    >
                                        {{ model.name }}
                                    </button>
                                </div>
                                <p class="text-xs text-muted-foreground">
                                    Used for quiz explanations, follow-up tutor chat, flashcard tutor, and semantic
                                    grading.
                                </p>
                                <p v-if="form.errors.ollama_tutor_model" class="text-xs text-destructive">
                                    {{ form.errors.ollama_tutor_model }}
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
                                    Saved API key will be removed when you click Save AI Settings.
                                </p>
                                <p v-else class="text-xs text-muted-foreground">
                                    Stored encrypted in the database using Laravel's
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

                            <div class="flex flex-col gap-1.5">
                                <div class="flex items-center justify-between gap-2">
                                    <Label for="google_ai_tutor_model">Tutor &amp; Explanations Model (Optional)</Label>
                                    <button
                                        v-if="form.google_ai_tutor_model"
                                        type="button"
                                        class="text-xs text-muted-foreground underline underline-offset-2 hover:text-foreground"
                                        @click="form.google_ai_tutor_model = ''"
                                    >
                                        Reset to default
                                    </button>
                                </div>
                                <Input
                                    id="google_ai_tutor_model"
                                    v-model="form.google_ai_tutor_model"
                                    type="text"
                                    :aria-invalid="Boolean(form.errors.google_ai_tutor_model)"
                                    :placeholder="`Leave blank to use ${form.google_ai_default_model || 'default model'}`"
                                />
                                <p class="text-xs text-muted-foreground">
                                    Optionally pair a faster/cheaper model (e.g.
                                    <code class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                        >gemini-2.5-flash-lite</code
                                    >) for tutor chat and explanations.
                                </p>
                                <p v-if="form.errors.google_ai_tutor_model" class="text-xs text-destructive">
                                    {{ form.errors.google_ai_tutor_model }}
                                </p>
                            </div>
                        </TabsContent>

                        <!-- OpenAI-Compatible Configuration -->
                        <TabsContent value="openai_compatible" class="mt-5 flex flex-col gap-5">
                            <Alert
                                :variant="!openaiChecked ? 'default' : isOpenAiConnected ? 'success' : 'destructive'"
                                class="flex flex-col justify-between gap-3 sm:flex-row sm:items-center"
                            >
                                <div class="flex items-start gap-2.5">
                                    <CheckCircle2
                                        v-if="openaiChecked && isOpenAiConnected"
                                        animate-on-mount
                                        class="mt-0.5 size-4 shrink-0"
                                    />
                                    <XCircle
                                        v-else-if="openaiChecked"
                                        animate-on-mount
                                        class="mt-0.5 size-4 shrink-0"
                                    />
                                    <Plug v-else class="mt-0.5 size-4 shrink-0" />
                                    <div>
                                        <AlertTitle>
                                            {{
                                                !openaiChecked
                                                    ? 'OpenAI-Compatible Endpoint Not Checked'
                                                    : isOpenAiConnected
                                                      ? 'Connected to OpenAI-Compatible API'
                                                      : 'Endpoint Unavailable'
                                            }}
                                        </AlertTitle>
                                        <AlertDescription v-if="openaiChecked && isOpenAiConnected">
                                            {{ openaiModels.length }} model{{ openaiModels.length === 1 ? '' : 's' }}
                                            listed from endpoint.
                                        </AlertDescription>
                                        <AlertDescription v-else-if="openaiChecked">
                                            {{ openaiError ?? 'Verify your base URL and API key, then test again.' }}
                                        </AlertDescription>
                                        <AlertDescription v-else>
                                            Click Test Connection to check reachability and load available models.
                                        </AlertDescription>
                                    </div>
                                </div>

                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    :disabled="testingOpenAi || probingInitialOpenAi || !form.openai_base_url.trim()"
                                    class="w-full shrink-0 bg-card sm:w-auto"
                                    @click="testOpenAiConnection"
                                >
                                    <RefreshCw :class="testingOpenAi || probingInitialOpenAi ? 'animate-spin' : ''" />
                                    {{ testingOpenAi || probingInitialOpenAi ? 'Testing…' : 'Test Connection' }}
                                </Button>
                            </Alert>

                            <div class="flex flex-col gap-1.5">
                                <div class="flex flex-wrap items-center justify-between gap-2">
                                    <Label for="openai_base_url">API Base URL</Label>
                                    <div class="flex flex-wrap items-center gap-1">
                                        <button
                                            v-for="preset in OPENAI_URL_PRESETS"
                                            :key="preset.label"
                                            type="button"
                                            class="rounded border border-border bg-secondary/50 px-2 py-0.5 text-[11px] font-medium text-foreground transition hover:bg-accent"
                                            @click="applyOpenAiPreset(preset)"
                                        >
                                            {{ preset.label }}
                                        </button>
                                    </div>
                                </div>
                                <Input
                                    id="openai_base_url"
                                    v-model="form.openai_base_url"
                                    type="url"
                                    :aria-invalid="Boolean(form.errors.openai_base_url)"
                                    :placeholder="OPENAI_URL_PLACEHOLDER"
                                />
                                <p class="text-xs text-muted-foreground">
                                    Base URL ending before
                                    <code class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                        >/chat/completions</code
                                    >
                                    (usually ends with
                                    <code class="rounded bg-secondary px-1 py-0.5 font-mono text-[11px] text-foreground"
                                        >/v1</code
                                    >).
                                </p>
                                <p v-if="form.errors.openai_base_url" class="text-xs text-destructive">
                                    {{ form.errors.openai_base_url }}
                                </p>
                            </div>

                            <div class="flex flex-col gap-1.5">
                                <div class="flex flex-wrap items-center justify-between gap-2">
                                    <Label for="openai_api_key">API Key (Optional for local servers)</Label>
                                    <div class="flex flex-wrap items-center gap-2">
                                        <Badge
                                            v-if="props.has_saved_openai_api_key && !form.clear_openai_api_key"
                                            variant="secondary"
                                            class="font-mono text-[11px]"
                                        >
                                            <KeyRound class="size-3" />
                                            Saved ({{ props.openai_api_key_preview }})
                                        </Badge>
                                        <Badge
                                            v-else-if="props.has_env_openai_api_key"
                                            variant="secondary"
                                            class="font-mono text-[11px]"
                                        >
                                            <KeyRound class="size-3" />
                                            From .env ({{ props.openai_api_key_preview }})
                                        </Badge>
                                        <Button
                                            v-if="props.has_saved_openai_api_key && !form.clear_openai_api_key"
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            class="h-6 text-destructive hover:text-destructive"
                                            @click="markClearOpenAiKey"
                                        >
                                            <Trash2 class="size-3" />
                                            Clear
                                        </Button>
                                    </div>
                                </div>

                                <div class="relative flex items-center">
                                    <Input
                                        id="openai_api_key"
                                        v-model="form.openai_api_key"
                                        :type="showOpenAiApiKey ? 'text' : 'password'"
                                        autocomplete="off"
                                        class="pr-10 font-mono text-sm"
                                        :aria-invalid="Boolean(form.errors.openai_api_key)"
                                        :placeholder="
                                            hasEffectiveOpenAiKey && !form.clear_openai_api_key
                                                ? 'Leave blank to keep existing API key'
                                                : 'sk-... (leave blank if endpoint requires no key)'
                                        "
                                        @input="handleOpenAiApiKeyInput"
                                    />
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon-xs"
                                        class="absolute right-1.5"
                                        :aria-label="showOpenAiApiKey ? 'Hide API key' : 'Show API key'"
                                        @click="showOpenAiApiKey = !showOpenAiApiKey"
                                    >
                                        <Transition name="icon-swap" mode="out-in">
                                            <EyeOff v-if="showOpenAiApiKey" key="hide-openai-key" />
                                            <Eye v-else key="show-openai-key" />
                                        </Transition>
                                    </Button>
                                </div>
                                <p v-if="form.clear_openai_api_key" class="text-xs text-warning">
                                    Saved API key will be removed when you click Save AI Settings.
                                </p>
                                <p v-if="form.errors.openai_api_key" class="text-xs text-destructive">
                                    {{ form.errors.openai_api_key }}
                                </p>
                            </div>

                            <div class="flex flex-col gap-1.5">
                                <Label for="openai_default_model">Default Generation Model</Label>
                                <Select v-if="openaiModels.length > 0" v-model="form.openai_default_model">
                                    <SelectTrigger id="openai_default_model" class="w-full">
                                        <SelectValue placeholder="Choose a model" />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectGroup>
                                            <SelectItem
                                                v-for="model in openaiModelOptions"
                                                :key="model.id"
                                                :value="model.id"
                                            >
                                                {{ model.id }}
                                                <span v-if="model.owned_by" class="text-muted-foreground">
                                                    ({{ model.owned_by }})
                                                </span>
                                            </SelectItem>
                                        </SelectGroup>
                                    </SelectContent>
                                </Select>
                                <Input
                                    v-else
                                    id="openai_default_model"
                                    v-model="form.openai_default_model"
                                    type="text"
                                    :aria-invalid="Boolean(form.errors.openai_default_model)"
                                    placeholder="gpt-4o-mini"
                                />
                                <p v-if="form.errors.openai_default_model" class="text-xs text-destructive">
                                    {{ form.errors.openai_default_model }}
                                </p>
                            </div>

                            <div class="flex flex-col gap-1.5">
                                <div class="flex items-center justify-between gap-2">
                                    <Label for="openai_tutor_model">Tutor &amp; Explanations Model (Optional)</Label>
                                    <button
                                        v-if="form.openai_tutor_model"
                                        type="button"
                                        class="text-xs text-muted-foreground underline underline-offset-2 hover:text-foreground"
                                        @click="form.openai_tutor_model = ''"
                                    >
                                        Reset to default
                                    </button>
                                </div>
                                <Input
                                    id="openai_tutor_model"
                                    v-model="form.openai_tutor_model"
                                    type="text"
                                    :aria-invalid="Boolean(form.errors.openai_tutor_model)"
                                    :placeholder="`Leave blank to use ${form.openai_default_model || 'default model'}`"
                                />
                                <div v-if="openaiModels.length > 0" class="flex flex-wrap gap-1">
                                    <button
                                        v-for="model in openaiModels.slice(0, 6)"
                                        :key="`openai-tutor-${model.id}`"
                                        type="button"
                                        class="rounded border border-border bg-secondary/50 px-2 py-0.5 text-[11px] text-foreground hover:bg-accent"
                                        @click="form.openai_tutor_model = model.id"
                                    >
                                        {{ model.id }}
                                    </button>
                                </div>
                                <p class="text-xs text-muted-foreground">
                                    Used for quiz explanations, follow-up tutor chat, flashcard tutor, and semantic
                                    grading.
                                </p>
                                <p v-if="form.errors.openai_tutor_model" class="text-xs text-destructive">
                                    {{ form.errors.openai_tutor_model }}
                                </p>
                            </div>
                        </TabsContent>
                    </Tabs>
                </CardContent>

                <CardFooter class="justify-end border-t border-border px-4 pt-4 sm:px-6">
                    <Button type="submit" class="w-full sm:w-auto" :disabled="form.processing">
                        <Loader2 v-if="form.processing" class="animate-spin" />
                        {{ form.processing ? 'Saving…' : 'Save AI Settings' }}
                    </Button>
                </CardFooter>
            </Card>
        </form>

        <!-- Global Token Optimization & Cache Section -->
        <Card class="gap-5 py-6 shadow-xs">
            <CardHeader class="px-4 pb-0 sm:px-6">
                <div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
                    <div>
                        <CardTitle class="flex items-center gap-2 text-base">
                            <Sparkles class="size-4 text-brand-spark" />
                            Global Token Optimization &amp; Cache
                        </CardTitle>
                        <CardDescription class="mt-1 text-xs">
                            GabayAI saves tokens automatically across all users using database caches, strict JSON
                            outputs, compact prompts, and reduced Gemini thinking overhead.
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
