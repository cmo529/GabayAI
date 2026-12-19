<script setup lang="ts">
import { Head, Link, useForm, usePage } from '@inertiajs/vue3';
import { Eye, EyeOff, Loader2, LogIn, Moon, Shield, Sun } from '@/components/icons';
import { computed, ref } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTheme } from '@/composables/useTheme';

const props = defineProps<{
    has_users: boolean;
}>();

const page = usePage();
const { theme, toggleTheme } = useTheme();
const showPassword = ref(false);

const flashToast = computed(() => {
    const flash = page.flash as Record<string, unknown> | undefined;
    return typeof flash?.toast === 'string' && flash.toast.trim().length > 0 ? flash.toast.trim() : null;
});

const form = useForm({
    email: '',
    password: '',
    remember: false,
});

function submit(): void {
    form.post('/login', {
        onFinish: () => {
            form.reset('password');
        },
    });
}
</script>

<template>
    <Head title="Sign In" />
    <div class="relative flex min-h-dvh flex-col items-center justify-center bg-background px-4 py-10 text-foreground">
        <div class="absolute top-4 right-4">
            <Button
                type="button"
                variant="outline"
                size="icon-sm"
                :aria-label="theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'"
                @click="toggleTheme"
            >
                <Sun v-if="theme === 'dark'" />
                <Moon v-else />
            </Button>
        </div>

        <div class="flex w-full max-w-md flex-col gap-5">
            <div class="flex flex-col items-center gap-2 text-center">
                <BrandMark size="lg" />
                <p class="text-sm text-muted-foreground">
                    AI-powered spaced-repetition flashcards and adaptive study quizzes
                </p>
            </div>

            <Alert v-if="flashToast" class="border-accent-border bg-accent-tint/50 text-foreground">
                <AlertDescription>{{ flashToast }}</AlertDescription>
            </Alert>

            <Alert v-if="!props.has_users" class="border-accent-border bg-accent-tint/40">
                <Shield class="size-4 text-primary" />
                <AlertDescription class="text-xs">
                    No accounts exist yet.
                    <Link href="/register" class="font-semibold text-primary underline underline-offset-4">
                        Create the first account
                    </Link>
                    to automatically initialize the workspace Admin.
                </AlertDescription>
            </Alert>

            <Card class="shadow-xs">
                <CardHeader>
                    <CardTitle class="text-xl">Sign in to your account</CardTitle>
                    <CardDescription>Enter your email and password to access your study decks.</CardDescription>
                </CardHeader>

                <form @submit.prevent="submit">
                    <CardContent class="flex flex-col gap-4">
                        <div class="flex flex-col gap-1.5">
                            <Label for="email">Email</Label>
                            <Input
                                id="email"
                                v-model="form.email"
                                type="email"
                                required
                                autofocus
                                autocomplete="email"
                                :aria-invalid="Boolean(form.errors.email)"
                                placeholder="you@example.com"
                            />
                            <p v-if="form.errors.email" class="text-xs text-destructive">{{ form.errors.email }}</p>
                        </div>

                        <div class="flex flex-col gap-1.5">
                            <Label for="password">Password</Label>
                            <div class="relative">
                                <Input
                                    id="password"
                                    v-model="form.password"
                                    :type="showPassword ? 'text' : 'password'"
                                    required
                                    autocomplete="current-password"
                                    :aria-invalid="Boolean(form.errors.password)"
                                    placeholder="••••••••"
                                    class="pr-10"
                                />
                                <button
                                    type="button"
                                    class="absolute inset-y-0 right-0 flex items-center px-3 text-muted-foreground hover:text-foreground"
                                    :aria-label="showPassword ? 'Hide password' : 'Show password'"
                                    @click="showPassword = !showPassword"
                                >
                                    <EyeOff v-if="showPassword" class="size-4" />
                                    <Eye v-else class="size-4" />
                                </button>
                            </div>
                            <p v-if="form.errors.password" class="text-xs text-destructive">
                                {{ form.errors.password }}
                            </p>
                        </div>

                        <div
                            class="flex items-center justify-between gap-3 rounded-lg border border-border/80 bg-muted/30 px-3 py-2.5"
                        >
                            <div>
                                <Label for="remember" class="cursor-pointer text-xs font-medium"
                                    >Keep me signed in</Label
                                >
                                <p class="text-[11px] text-muted-foreground">Stay logged in on this browser</p>
                            </div>
                            <Switch
                                id="remember"
                                :model-value="form.remember"
                                aria-label="Keep me signed in"
                                @update:model-value="form.remember = Boolean($event)"
                            />
                        </div>
                    </CardContent>

                    <CardFooter class="mt-4 flex flex-col gap-3">
                        <Button type="submit" class="w-full" :disabled="form.processing">
                            <Loader2 v-if="form.processing" class="animate-spin" />
                            <LogIn v-else />
                            {{ form.processing ? 'Signing in…' : 'Sign in' }}
                        </Button>

                        <p class="text-center text-xs text-muted-foreground">
                            New to GabayAI?
                            <Link
                                href="/register"
                                class="font-semibold text-primary underline-offset-4 hover:underline"
                            >
                                Create an account
                            </Link>
                        </p>
                    </CardFooter>
                </form>
            </Card>
        </div>
    </div>
</template>
