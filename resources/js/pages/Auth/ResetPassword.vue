<script setup lang="ts">
import { Head, Link, useForm } from '@inertiajs/vue3';
import { AlertCircle, Eye, EyeOff, KeyRound, Loader2, Moon, Sun } from '@/components/icons';
import { ref } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTheme } from '@/composables/useTheme';
import { formatDateTime } from '@/lib/formatters';

const props = defineProps<{
    valid: boolean;
    token: string;
    email: string | null;
    expires_at: string | null;
    invalid_reason: string | null;
}>();

const { theme, toggleTheme } = useTheme();
const showPassword = ref(false);

const form = useForm({
    token: props.token,
    password: '',
    password_confirmation: '',
});

function submit(): void {
    form.post('/reset-password', {
        onError: () => {
            form.reset('password', 'password_confirmation');
        },
    });
}
</script>

<template>
    <Head title="Reset Password" />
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
                <p class="text-sm text-muted-foreground">Set a new password for your GabayAI account</p>
            </div>

            <Card v-if="!valid" class="shadow-xs">
                <CardHeader>
                    <CardTitle class="text-xl">Reset link unavailable</CardTitle>
                    <CardDescription>This one-time password reset link cannot be used.</CardDescription>
                </CardHeader>
                <CardContent>
                    <Alert variant="destructive">
                        <AlertCircle class="size-4" />
                        <AlertTitle>Invalid or expired link</AlertTitle>
                        <AlertDescription>
                            {{ invalid_reason ?? 'Ask an administrator to generate a new password reset link.' }}
                        </AlertDescription>
                    </Alert>
                </CardContent>
                <CardFooter>
                    <Button as-child class="w-full" variant="outline">
                        <Link href="/login">Back to Sign In</Link>
                    </Button>
                </CardFooter>
            </Card>

            <Card v-else class="shadow-xs">
                <CardHeader>
                    <CardTitle class="text-xl">Choose a new password</CardTitle>
                    <CardDescription>
                        Single-use reset link
                        <template v-if="expires_at"> · expires {{ formatDateTime(expires_at) }}</template>
                    </CardDescription>
                </CardHeader>

                <form @submit.prevent="submit">
                    <CardContent class="flex flex-col gap-4">
                        <div class="flex flex-col gap-1.5">
                            <Label for="reset-email">Account Email</Label>
                            <Input
                                id="reset-email"
                                :model-value="email ?? ''"
                                type="email"
                                readonly
                                autocomplete="username"
                                class="bg-muted/50 text-muted-foreground"
                            />
                        </div>

                        <div class="flex flex-col gap-1.5">
                            <Label for="reset-password">New Password</Label>
                            <div class="relative">
                                <Input
                                    id="reset-password"
                                    v-model="form.password"
                                    :type="showPassword ? 'text' : 'password'"
                                    required
                                    autofocus
                                    autocomplete="new-password"
                                    :aria-invalid="Boolean(form.errors.password)"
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

                        <div class="flex flex-col gap-1.5">
                            <Label for="reset-password-confirm">Confirm New Password</Label>
                            <Input
                                id="reset-password-confirm"
                                v-model="form.password_confirmation"
                                :type="showPassword ? 'text' : 'password'"
                                required
                                autocomplete="new-password"
                            />
                        </div>

                        <p v-if="form.errors.token" class="text-xs text-destructive">
                            {{ form.errors.token }}
                        </p>
                    </CardContent>

                    <CardFooter class="mt-4 flex flex-col gap-3">
                        <Button type="submit" class="w-full" :disabled="form.processing">
                            <Loader2 v-if="form.processing" class="animate-spin" />
                            <KeyRound v-else />
                            {{ form.processing ? 'Resetting password…' : 'Set New Password' }}
                        </Button>
                        <Link
                            href="/login"
                            class="text-center text-xs text-muted-foreground underline-offset-4 hover:underline"
                        >
                            Back to Sign In
                        </Link>
                    </CardFooter>
                </form>
            </Card>
        </div>
    </div>
</template>
