<script setup lang="ts">
import { Head, router, useForm, usePage } from '@inertiajs/vue3';
import {
    AlertTriangle,
    Check,
    CheckCircle2,
    Download,
    Eye,
    EyeOff,
    Loader2,
    Lock,
    LogOut,
    Monitor,
    Moon,
    Palette,
    Shield,
    Smartphone,
    Sparkles,
    Sun,
    Swords,
    Trash2,
    User,
    Volume2,
    VolumeX,
    XCircle,
} from '@/components/icons';
import { computed, onMounted, ref, watch } from 'vue';

import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useQuizBattleSettings } from '@/composables/useQuizBattleSettings';
import { useQuizSounds } from '@/composables/useQuizSounds';
import { type ThemeMode, useTheme } from '@/composables/useTheme';
import { clearOfflineReviews } from '@/lib/offlineReviewQueue';
import { type PwaStatusInfo, clearOfflineStudyCaches, getPwaStatus } from '@/lib/pwa';
import type { QuizSoundVolume } from '@/lib/quizAudio';
import type { BattleStartingLives } from '@/lib/quizBattle';
import type { AuthUser, SchedulerAlgorithm } from '@/types/gabay';

const { theme, themeMode, colorTheme, colorThemes, setThemeMode, setColorTheme } = useTheme();
const { soundEnabled, soundVolume, volumeOptions, setSoundEnabled, setSoundVolume, previewCue } = useQuizSounds();
const { battleModeEnabled, battleStartingLives, livesOptions, setBattleModeEnabled, setBattleStartingLives } =
    useQuizBattleSettings();

const orderedLivesOptions = computed(() => [...livesOptions].sort((a, b) => a.value - b.value));
const activeLivesDescription = computed(
    () => livesOptions.find((option) => option.value === battleStartingLives.value)?.description ?? '',
);

function handleSoundToggle(next: boolean): void {
    setSoundEnabled(next);
}

function selectSoundVolume(volume: QuizSoundVolume): void {
    setSoundVolume(volume);
    if (soundEnabled.value) {
        previewCue('correct');
    }
}

function handleBattleToggle(next: boolean): void {
    setBattleModeEnabled(next);
}

function selectBattleStartingLives(lives: BattleStartingLives): void {
    setBattleStartingLives(lives);
}

const themeModeOptions: Array<{
    value: ThemeMode;
    label: string;
    icon: typeof Moon;
}> = [
    { value: 'dark', label: 'Dark', icon: Moon },
    { value: 'light', label: 'Light', icon: Sun },
    { value: 'system', label: 'System', icon: Monitor },
];

const page = usePage<{
    auth?: { user: AuthUser | null };
}>();
const authUser = computed(() => page.props.auth?.user ?? null);

const profileForm = useForm({
    name: authUser.value?.name ?? '',
    email: authUser.value?.email ?? '',
});

const studyPrefsForm = useForm<{
    scheduler: SchedulerAlgorithm;
    daily_new_limit: string;
    daily_review_limit: string;
}>({
    scheduler: authUser.value?.scheduler ?? 'sm2',
    daily_new_limit: authUser.value?.daily_new_limit != null ? String(authUser.value.daily_new_limit) : '',
    daily_review_limit: authUser.value?.daily_review_limit != null ? String(authUser.value.daily_review_limit) : '',
});

watch(authUser, (nextUser) => {
    if (!nextUser) return;
    if (!profileForm.isDirty) {
        profileForm.name = nextUser.name;
        profileForm.email = nextUser.email;
    }
    if (!studyPrefsForm.isDirty) {
        studyPrefsForm.scheduler = nextUser.scheduler ?? 'sm2';
        studyPrefsForm.daily_new_limit = nextUser.daily_new_limit != null ? String(nextUser.daily_new_limit) : '';
        studyPrefsForm.daily_review_limit =
            nextUser.daily_review_limit != null ? String(nextUser.daily_review_limit) : '';
    }
});

function saveStudyPreferences(): void {
    studyPrefsForm
        .transform((data) => ({
            scheduler: data.scheduler,
            daily_new_limit: data.daily_new_limit.trim() ? Number(data.daily_new_limit) : null,
            daily_review_limit: data.daily_review_limit.trim() ? Number(data.daily_review_limit) : null,
        }))
        .put('/settings/study-preferences', {
            preserveScroll: true,
        });
}

const showPasswordFields = ref(false);
const passwordForm = useForm({
    current_password: '',
    password: '',
    password_confirmation: '',
});

function saveProfile(): void {
    profileForm.put('/settings/profile', {
        preserveScroll: true,
    });
}

function savePassword(): void {
    passwordForm.put('/settings/password', {
        preserveScroll: true,
        onSuccess: () => {
            passwordForm.reset();
            showPasswordFields.value = false;
        },
        onError: () => {
            passwordForm.reset('current_password', 'password', 'password_confirmation');
        },
    });
}

function signOut(): void {
    void clearOfflineStudyCaches();
    void clearOfflineReviews();
    router.post('/logout');
}

const pwaStatus = ref<PwaStatusInfo>({ availability: 'unsupported', isStandalone: false, origin: '' });
onMounted(() => {
    pwaStatus.value = getPwaStatus();
});

const deleteDialogOpen = ref(false);
const deleteAccountForm = useForm({
    current_password: '',
});

function handleDeleteDialogChange(open: boolean): void {
    if (!open && deleteAccountForm.processing) return;
    deleteDialogOpen.value = open;
    if (!open) {
        deleteAccountForm.reset();
        deleteAccountForm.clearErrors();
    }
}

function submitDeleteAccount(): void {
    deleteAccountForm.delete('/settings/account', {
        onSuccess: () => {
            void clearOfflineStudyCaches();
            void clearOfflineReviews();
        },
        onError: () => {
            deleteAccountForm.reset('current_password');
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
                Manage your account, workspace theme, and quiz sound cues.
            </p>
        </div>

        <!-- Account & Security Section -->
        <Card v-if="authUser" class="gap-5 py-6 shadow-xs">
            <CardHeader class="px-4 pb-0 sm:px-6">
                <div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
                    <div>
                        <CardTitle class="flex items-center gap-2 text-base">
                            <User class="size-4 text-primary" />
                            Account &amp; Security
                        </CardTitle>
                        <CardDescription class="mt-1 text-xs">
                            Update your profile details, change your password, or sign out of this session.
                        </CardDescription>
                    </div>
                    <div class="flex items-center gap-2">
                        <Badge :variant="authUser.role === 'admin' ? 'tint' : 'secondary'" class="capitalize">
                            <Shield v-if="authUser.role === 'admin'" class="size-3" />
                            {{ authUser.role }}
                        </Badge>
                        <Button type="button" variant="outline" size="xs" @click="signOut">
                            <LogOut />
                            Sign out
                        </Button>
                    </div>
                </div>
            </CardHeader>

            <CardContent class="flex flex-col gap-6 px-4 sm:px-6">
                <form class="flex flex-col gap-4" @submit.prevent="saveProfile">
                    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                        <div class="flex flex-col gap-1.5">
                            <Label for="profile_name">Display Name</Label>
                            <Input
                                id="profile_name"
                                v-model="profileForm.name"
                                type="text"
                                required
                                maxlength="120"
                                :aria-invalid="Boolean(profileForm.errors.name)"
                            />
                            <p v-if="profileForm.errors.name" class="text-xs text-destructive">
                                {{ profileForm.errors.name }}
                            </p>
                        </div>

                        <div class="flex flex-col gap-1.5">
                            <Label for="profile_email">Email</Label>
                            <Input
                                id="profile_email"
                                v-model="profileForm.email"
                                type="email"
                                required
                                maxlength="255"
                                :aria-invalid="Boolean(profileForm.errors.email)"
                            />
                            <p v-if="profileForm.errors.email" class="text-xs text-destructive">
                                {{ profileForm.errors.email }}
                            </p>
                        </div>
                    </div>

                    <div class="flex justify-end">
                        <Button type="submit" size="sm" :disabled="profileForm.processing">
                            <Loader2 v-if="profileForm.processing" class="animate-spin" />
                            {{ profileForm.processing ? 'Saving…' : 'Save Profile' }}
                        </Button>
                    </div>
                </form>

                <div class="border-t border-border pt-5">
                    <div class="mb-3 flex items-center justify-between gap-2">
                        <div>
                            <h3 class="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                                <Lock class="size-3.5 text-muted-foreground" />
                                Change Password
                            </h3>
                            <p class="text-xs text-muted-foreground">
                                Updating your password automatically signs out all other active sessions.
                            </p>
                        </div>
                        <Button
                            type="button"
                            variant="ghost"
                            size="xs"
                            @click="showPasswordFields = !showPasswordFields"
                        >
                            <EyeOff v-if="showPasswordFields" />
                            <Eye v-else />
                            {{ showPasswordFields ? 'Hide' : 'Show' }}
                        </Button>
                    </div>

                    <form class="flex flex-col gap-4" @submit.prevent="savePassword">
                        <div class="grid grid-cols-1 gap-4 sm:grid-cols-3">
                            <div class="flex flex-col gap-1.5">
                                <Label for="current_password">Current Password</Label>
                                <Input
                                    id="current_password"
                                    v-model="passwordForm.current_password"
                                    :type="showPasswordFields ? 'text' : 'password'"
                                    required
                                    autocomplete="current-password"
                                    :aria-invalid="Boolean(passwordForm.errors.current_password)"
                                />
                                <p v-if="passwordForm.errors.current_password" class="text-xs text-destructive">
                                    {{ passwordForm.errors.current_password }}
                                </p>
                            </div>

                            <div class="flex flex-col gap-1.5">
                                <Label for="new_password">New Password</Label>
                                <Input
                                    id="new_password"
                                    v-model="passwordForm.password"
                                    :type="showPasswordFields ? 'text' : 'password'"
                                    required
                                    autocomplete="new-password"
                                    :aria-invalid="Boolean(passwordForm.errors.password)"
                                />
                                <p v-if="passwordForm.errors.password" class="text-xs text-destructive">
                                    {{ passwordForm.errors.password }}
                                </p>
                            </div>

                            <div class="flex flex-col gap-1.5">
                                <Label for="new_password_confirmation">Confirm Password</Label>
                                <Input
                                    id="new_password_confirmation"
                                    v-model="passwordForm.password_confirmation"
                                    :type="showPasswordFields ? 'text' : 'password'"
                                    required
                                    autocomplete="new-password"
                                    :aria-invalid="Boolean(passwordForm.errors.password_confirmation)"
                                />
                                <p v-if="passwordForm.errors.password_confirmation" class="text-xs text-destructive">
                                    {{ passwordForm.errors.password_confirmation }}
                                </p>
                            </div>
                        </div>

                        <div class="flex justify-end">
                            <Button type="submit" variant="outline" size="sm" :disabled="passwordForm.processing">
                                <Loader2 v-if="passwordForm.processing" class="animate-spin" />
                                {{ passwordForm.processing ? 'Updating…' : 'Update Password' }}
                            </Button>
                        </div>
                    </form>
                </div>
            </CardContent>
        </Card>

        <!-- Spaced Repetition & Daily Limits Section -->
        <Card v-if="authUser" class="gap-5 py-6 shadow-xs">
            <CardHeader class="px-4 pb-0 sm:px-6">
                <CardTitle class="flex items-center gap-2 text-base">
                    <Sparkles class="size-4 text-primary" />
                    Spaced Repetition &amp; Daily Limits
                </CardTitle>
                <CardDescription class="mt-1 text-xs">
                    Choose your scheduling algorithm and optionally cap new cards or total reviews shown per day.
                </CardDescription>
            </CardHeader>

            <CardContent class="px-4 sm:px-6">
                <form class="flex flex-col gap-5" @submit.prevent="saveStudyPreferences">
                    <div class="flex flex-col gap-2">
                        <Label>Scheduling Algorithm</Label>
                        <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                            <button
                                v-for="option in [
                                    {
                                        value: 'sm2',
                                        title: 'SM-2 (Default)',
                                        description: 'Classic ease-factor intervals (1d → 6d → ×EF).',
                                    },
                                    {
                                        value: 'fsrs',
                                        title: 'FSRS-4.5 (Adaptive)',
                                        description:
                                            'Modern memory stability & difficulty modeling targeting 90% recall.',
                                    },
                                ] as const"
                                :key="option.value"
                                type="button"
                                class="flex flex-col items-start gap-1 rounded-xl border p-3.5 text-left transition-all duration-150"
                                :class="
                                    studyPrefsForm.scheduler === option.value
                                        ? 'border-primary bg-accent-tint/45 shadow-xs'
                                        : 'border-border bg-card hover:border-foreground/50'
                                "
                                @click="studyPrefsForm.scheduler = option.value"
                            >
                                <span class="text-sm font-semibold text-foreground">{{ option.title }}</span>
                                <span class="text-xs text-muted-foreground">{{ option.description }}</span>
                            </button>
                        </div>
                        <p v-if="studyPrefsForm.errors.scheduler" class="text-xs text-destructive">
                            {{ studyPrefsForm.errors.scheduler }}
                        </p>
                    </div>

                    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                        <div class="flex flex-col gap-1.5">
                            <Label for="daily_new_limit">Daily New Cards Limit</Label>
                            <Input
                                id="daily_new_limit"
                                v-model="studyPrefsForm.daily_new_limit"
                                type="number"
                                min="1"
                                max="500"
                                placeholder="Unlimited (blank)"
                                :aria-invalid="Boolean(studyPrefsForm.errors.daily_new_limit)"
                            />
                            <p class="text-[11px] text-muted-foreground">
                                1–500 unreviewed cards per day, or leave blank.
                            </p>
                            <p v-if="studyPrefsForm.errors.daily_new_limit" class="text-xs text-destructive">
                                {{ studyPrefsForm.errors.daily_new_limit }}
                            </p>
                        </div>

                        <div class="flex flex-col gap-1.5">
                            <Label for="daily_review_limit">Daily Review Limit</Label>
                            <Input
                                id="daily_review_limit"
                                v-model="studyPrefsForm.daily_review_limit"
                                type="number"
                                min="1"
                                max="2000"
                                placeholder="Unlimited (blank)"
                                :aria-invalid="Boolean(studyPrefsForm.errors.daily_review_limit)"
                            />
                            <p class="text-[11px] text-muted-foreground">1–2000 reviews per day, or leave blank.</p>
                            <p v-if="studyPrefsForm.errors.daily_review_limit" class="text-xs text-destructive">
                                {{ studyPrefsForm.errors.daily_review_limit }}
                            </p>
                        </div>
                    </div>

                    <div class="flex justify-end">
                        <Button type="submit" size="sm" :disabled="studyPrefsForm.processing">
                            <Loader2 v-if="studyPrefsForm.processing" class="animate-spin" />
                            {{ studyPrefsForm.processing ? 'Saving…' : 'Save Study Preferences' }}
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>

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

        <!-- Quiz Sound Cues Section -->
        <Card class="gap-5 py-6 shadow-xs">
            <CardHeader class="px-4 pb-0 sm:px-6">
                <div class="flex items-start justify-between gap-3">
                    <div>
                        <CardTitle class="flex items-center gap-2 text-base">
                            <Volume2 v-if="soundEnabled" class="size-4 text-primary" />
                            <VolumeX v-else class="size-4 text-muted-foreground" />
                            Quiz Sound Cues
                        </CardTitle>
                        <CardDescription class="mt-1 text-xs">
                            Play gentle audio feedback when you answer quiz questions right or wrong. Changes apply
                            immediately on this device.
                        </CardDescription>
                    </div>
                    <Badge variant="tint" class="shrink-0 text-[11px]">Auto-saved</Badge>
                </div>
            </CardHeader>

            <CardContent class="flex flex-col gap-5 px-4 sm:px-6">
                <div
                    class="flex items-center justify-between gap-4 rounded-xl border border-border bg-secondary/35 px-3.5 py-3"
                >
                    <div class="min-w-0">
                        <Label for="quiz_sound_enabled" class="cursor-pointer">Answer sound cues</Label>
                        <p class="mt-0.5 text-xs text-muted-foreground">
                            Soft chime for correct answers and a muted tap for missed answers.
                        </p>
                    </div>
                    <Switch
                        id="quiz_sound_enabled"
                        :model-value="soundEnabled"
                        aria-label="Enable quiz sound cues"
                        @update:model-value="handleSoundToggle"
                    />
                </div>

                <div class="flex flex-col gap-2" :class="!soundEnabled ? 'opacity-50' : ''">
                    <Label>Cue volume</Label>
                    <div class="grid grid-cols-3 gap-2 rounded-xl border border-border bg-secondary/50 p-1">
                        <button
                            v-for="option in volumeOptions"
                            :key="option.value"
                            type="button"
                            :disabled="!soundEnabled"
                            class="inline-flex items-center justify-center rounded-lg px-3 py-2 text-xs font-medium transition-all duration-150 disabled:pointer-events-none"
                            :class="
                                soundVolume === option.value
                                    ? 'bg-primary text-primary-foreground shadow-xs'
                                    : 'text-muted-foreground hover:bg-card/70 hover:text-foreground'
                            "
                            :aria-pressed="soundVolume === option.value"
                            @click="selectSoundVolume(option.value)"
                        >
                            {{ option.label }}
                        </button>
                    </div>
                </div>

                <div class="flex flex-col gap-2" :class="!soundEnabled ? 'opacity-50' : ''">
                    <Label>Preview cues</Label>
                    <div class="flex flex-wrap items-center gap-2">
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            :disabled="!soundEnabled"
                            @click="previewCue('correct')"
                        >
                            <CheckCircle2 class="text-success" />
                            Correct cue
                        </Button>
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            :disabled="!soundEnabled"
                            @click="previewCue('incorrect')"
                        >
                            <XCircle class="text-destructive" />
                            Incorrect cue
                        </Button>
                    </div>
                </div>
            </CardContent>
        </Card>

        <!-- Quiz Battle Mode Section -->
        <Card class="gap-5 py-6 shadow-xs">
            <CardHeader class="px-4 pb-0 sm:px-6">
                <div class="flex items-start justify-between gap-3">
                    <div>
                        <CardTitle class="flex items-center gap-2 text-base">
                            <Swords
                                class="size-4"
                                :class="battleModeEnabled ? 'text-primary' : 'text-muted-foreground'"
                            />
                            Quiz Battle Mode
                        </CardTitle>
                        <CardDescription class="mt-1 text-xs">
                            Turn quizzes into a study monster battle on this device. Battle Mode is opt-in and can also
                            be toggled anytime from the quiz topbar or setup dialog.
                        </CardDescription>
                    </div>
                    <Badge variant="tint" class="shrink-0 text-[11px]">Auto-saved</Badge>
                </div>
            </CardHeader>

            <CardContent class="flex flex-col gap-5 px-4 sm:px-6">
                <div
                    class="flex items-center justify-between gap-4 rounded-xl border border-border bg-secondary/35 px-3.5 py-3"
                >
                    <div class="min-w-0">
                        <Label for="quiz_battle_enabled" class="cursor-pointer">Enable Monster Battle Mode</Label>
                        <p class="mt-0.5 text-xs text-muted-foreground">
                            Deal damage with right answers, build streak crits, and protect your hearts against study
                            monsters.
                        </p>
                    </div>
                    <Switch
                        id="quiz_battle_enabled"
                        :model-value="battleModeEnabled"
                        aria-label="Enable quiz battle mode"
                        @update:model-value="handleBattleToggle"
                    />
                </div>

                <div class="flex flex-col gap-2" :class="!battleModeEnabled ? 'opacity-50' : ''">
                    <Label>Default starting lives</Label>
                    <div
                        class="grid grid-cols-3 gap-2 rounded-xl border border-border bg-secondary/50 p-1"
                        role="group"
                        aria-label="Default starting lives"
                    >
                        <button
                            v-for="option in orderedLivesOptions"
                            :key="option.value"
                            type="button"
                            :disabled="!battleModeEnabled"
                            class="flex flex-col items-center justify-center rounded-lg px-2 py-2.5 text-center transition-all duration-150 disabled:pointer-events-none sm:px-3"
                            :class="
                                battleStartingLives === option.value
                                    ? 'bg-primary text-primary-foreground shadow-xs'
                                    : 'text-muted-foreground hover:bg-card/70 hover:text-foreground'
                            "
                            :aria-pressed="battleStartingLives === option.value"
                            @click="selectBattleStartingLives(option.value)"
                        >
                            <span class="text-xs font-medium leading-tight sm:hidden">{{ option.shortLabel }}</span>
                            <span class="hidden text-xs font-medium leading-tight sm:inline">{{ option.label }}</span>
                            <span
                                class="mt-0.5 hidden text-[11px] leading-snug sm:inline"
                                :class="
                                    battleStartingLives === option.value
                                        ? 'text-primary-foreground/85'
                                        : 'text-muted-foreground'
                                "
                            >
                                {{ option.description }}
                            </span>
                        </button>
                    </div>
                    <p v-if="activeLivesDescription" class="text-[11px] text-muted-foreground sm:hidden">
                        {{ activeLivesDescription }}
                    </p>
                </div>
            </CardContent>
        </Card>

        <!-- Offline Study & Installable App Section -->
        <Card class="gap-4 py-6 shadow-xs">
            <CardHeader class="px-4 pb-0 sm:px-6">
                <div class="flex items-start justify-between gap-3">
                    <div>
                        <CardTitle class="flex items-center gap-2 text-base">
                            <Smartphone class="size-4 text-primary" />
                            Mobile App &amp; Offline Study
                        </CardTitle>
                        <CardDescription class="mt-1 text-xs">
                            Install GabayAI as an app and keep studying visited flashcard decks offline.
                        </CardDescription>
                    </div>
                    <Badge
                        :variant="
                            pwaStatus.availability === 'ready'
                                ? 'success'
                                : pwaStatus.availability === 'insecure_origin'
                                  ? 'warning'
                                  : 'secondary'
                        "
                        class="shrink-0 text-[11px]"
                    >
                        {{
                            pwaStatus.isStandalone
                                ? 'Installed'
                                : pwaStatus.availability === 'ready'
                                  ? 'Ready'
                                  : pwaStatus.availability === 'insecure_origin'
                                    ? 'HTTPS / Localhost needed'
                                    : 'Unavailable'
                        }}
                    </Badge>
                </div>
            </CardHeader>
            <CardContent class="px-4 text-xs text-muted-foreground sm:px-6">
                <p v-if="pwaStatus.availability === 'ready'">
                    Offline caching is active on this browser. Visited flashcard study sessions stay available offline
                    and reviews sync automatically when you reconnect.
                </p>
                <p v-else-if="pwaStatus.availability === 'insecure_origin'">
                    You are accessing GabayAI over plain HTTP ({{ pwaStatus.origin }}). Browsers enable Service Workers
                    and PWA install only on <code class="font-mono">localhost</code> or
                    <code class="font-mono">https://</code>
                    origins. Flashcard reviews queued while disconnected on this tab will still sync once reconnected.
                </p>
                <p v-else>Service Workers are not supported by this browser context.</p>
            </CardContent>
        </Card>

        <!-- Data Portability & Account Deletion -->
        <Card v-if="authUser" class="gap-5 py-6 shadow-xs">
            <CardHeader class="px-4 pb-0 sm:px-6">
                <CardTitle class="flex items-center gap-2 text-base">
                    <Download class="size-4 text-primary" />
                    Your Data &amp; Account Lifecycle
                </CardTitle>
                <CardDescription class="mt-1 text-xs">
                    Download a portable copy of your study decks and learning history, or permanently delete your
                    account.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-5 px-4 sm:px-6">
                <div
                    class="flex flex-col justify-between gap-3 rounded-xl border border-border bg-secondary/30 p-4 sm:flex-row sm:items-center"
                >
                    <div class="min-w-0">
                        <p class="text-sm font-semibold text-foreground">Export personal data</p>
                        <p class="mt-0.5 text-xs text-muted-foreground">
                            Downloads a JSON archive containing your profile, tags, decks, flashcards, quiz questions,
                            bookmarks, and review history (excluding passwords and API keys).
                        </p>
                    </div>
                    <Button as-child variant="outline" size="sm" class="shrink-0">
                        <a href="/settings/export" download>
                            <Download />
                            Download JSON Archive
                        </a>
                    </Button>
                </div>

                <div
                    class="flex flex-col justify-between gap-3 rounded-xl border border-danger-border bg-danger-subtle/50 p-4 sm:flex-row sm:items-center"
                >
                    <div class="min-w-0">
                        <p class="flex items-center gap-1.5 text-sm font-semibold text-destructive">
                            <AlertTriangle class="size-4" />
                            Delete account
                        </p>
                        <p class="mt-0.5 text-xs text-muted-foreground">
                            Permanently deletes your account, owned decks, uploaded study files, and review history.
                        </p>
                    </div>
                    <Button
                        type="button"
                        variant="destructive"
                        size="sm"
                        class="shrink-0"
                        @click="handleDeleteDialogChange(true)"
                    >
                        <Trash2 />
                        Delete Account
                    </Button>
                </div>
            </CardContent>
        </Card>
    </div>

    <Dialog :open="deleteDialogOpen" @update:open="handleDeleteDialogChange">
        <DialogContent class="sm:max-w-md">
            <DialogHeader>
                <DialogTitle>Delete your account permanently?</DialogTitle>
                <DialogDescription>
                    This action cannot be undone. Enter your current password to permanently erase your account and all
                    study data.
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submitDeleteAccount">
                <div class="flex flex-col gap-1.5">
                    <Label for="delete-account-password">Current Password</Label>
                    <Input
                        id="delete-account-password"
                        v-model="deleteAccountForm.current_password"
                        type="password"
                        required
                        autocomplete="current-password"
                        :aria-invalid="Boolean(deleteAccountForm.errors.current_password)"
                    />
                    <p v-if="deleteAccountForm.errors.current_password" class="text-xs text-destructive">
                        {{ deleteAccountForm.errors.current_password }}
                    </p>
                </div>

                <DialogFooter>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="deleteAccountForm.processing"
                        @click="handleDeleteDialogChange(false)"
                    >
                        Cancel
                    </Button>
                    <Button type="submit" variant="destructive" :disabled="deleteAccountForm.processing">
                        <Loader2 v-if="deleteAccountForm.processing" class="animate-spin" />
                        {{ deleteAccountForm.processing ? 'Deleting…' : 'Permanently Delete Account' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
