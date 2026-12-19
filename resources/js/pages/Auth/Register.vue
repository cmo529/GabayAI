<script setup lang="ts">
import { Head, Link, useForm } from '@inertiajs/vue3';
import { Eye, EyeOff, Loader2, Moon, Shield, Sun, UserPlus } from '@/components/icons';
import { ref } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTheme } from '@/composables/useTheme';

const props = defineProps<{
    is_first_user: boolean;
}>();

const { theme, toggleTheme } = useTheme();
const showPassword = ref(false);

const form = useForm({
    name: '',
    email: '',
    password: '',
    password_confirmation: '',
});

function submit(): void {
    form.post('/register', {
        onFinish: () => {
            form.reset('password', 'password_confirmation');
        },
    });
}
</script>

<template>
    <Head title="Create Account" />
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
                    Create your personal study account to organize private decks and explore public ones
                </p>
            </div>

            <Alert v-if="props.is_first_user" class="border-accent-border bg-accent-tint/50">
                <Shield class="size-4 text-primary" />
                <div>
                    <AlertTitle class="text-xs font-semibold">Initial Admin Setup</AlertTitle>
                    <AlertDescription class="text-xs">
                        You are creating the first account on this workspace, so it will automatically receive the
                        <strong>Admin</strong> role.
                    </AlertDescription>
                </div>
            </Alert>

            <Card class="shadow-xs">
                <CardHeader>
                    <CardTitle class="text-xl">Create your account</CardTitle>
                    <CardDescription>Get started with private and public study decks.</CardDescription>
                </CardHeader>

                <form @submit.prevent="submit">
                    <CardContent class="flex flex-col gap-4">
                        <div class="flex flex-col gap-1.5">
                            <Label for="name">Full Name</Label>
                            <Input
                                id="name"
                                v-model="form.name"
                                type="text"
                                required
                                autofocus
                                maxlength="120"
                                autocomplete="name"
                                :aria-invalid="Boolean(form.errors.name)"
                                placeholder="Ada Lovelace"
                            />
                            <p v-if="form.errors.name" class="text-xs text-destructive">{{ form.errors.name }}</p>
                        </div>

                        <div class="flex flex-col gap-1.5">
                            <Label for="email">Email</Label>
                            <Input
                                id="email"
                                v-model="form.email"
                                type="email"
                                required
                                maxlength="255"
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
                                    autocomplete="new-password"
                                    :aria-invalid="Boolean(form.errors.password)"
                                    placeholder="At least 8 characters"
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
                            <Label for="password_confirmation">Confirm Password</Label>
                            <Input
                                id="password_confirmation"
                                v-model="form.password_confirmation"
                                :type="showPassword ? 'text' : 'password'"
                                required
                                autocomplete="new-password"
                                :aria-invalid="Boolean(form.errors.password_confirmation)"
                                placeholder="Re-enter your password"
                            />
                            <p v-if="form.errors.password_confirmation" class="text-xs text-destructive">
                                {{ form.errors.password_confirmation }}
                            </p>
                        </div>
                    </CardContent>

                    <CardFooter class="mt-4 flex flex-col gap-3">
                        <Button type="submit" class="w-full" :disabled="form.processing">
                            <Loader2 v-if="form.processing" class="animate-spin" />
                            <UserPlus v-else />
                            {{ form.processing ? 'Creating account…' : 'Create account' }}
                        </Button>

                        <p class="text-center text-xs text-muted-foreground">
                            Already have an account?
                            <Link href="/login" class="font-semibold text-primary underline-offset-4 hover:underline">
                                Sign in
                            </Link>
                        </p>
                    </CardFooter>
                </form>
            </Card>
        </div>
    </div>
</template>
