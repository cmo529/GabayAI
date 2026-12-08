<script setup lang="ts">
import { Head, Link } from '@inertiajs/vue3';
import { ArrowLeft } from '@/components/icons';
import { computed } from 'vue';

import BrandMark from '@/components/BrandMark.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';

const props = defineProps<{
    status: number;
}>();

const title = computed(() => {
    const map: Record<number, string> = {
        503: 'Service Unavailable',
        500: 'Server Error',
        404: 'Page Not Found',
        403: 'Forbidden',
    };
    return map[props.status] ?? 'Unexpected Error';
});

const description = computed(() => {
    const map: Record<number, string> = {
        503: 'GabayAI is temporarily unavailable. Please try again shortly.',
        500: 'Something went wrong on our side.',
        404: 'The study deck or page you requested could not be found.',
        403: 'You do not have permission to access this resource.',
    };
    return map[props.status] ?? 'An unexpected error occurred.';
});
</script>

<template>
    <Head :title="`${status} — ${title}`" />
    <main class="flex min-h-dvh items-center justify-center bg-background px-4 text-center">
        <Card class="w-full max-w-md py-8 shadow-xs animate-in fade-in-0 zoom-in-95 duration-200">
            <CardHeader class="flex flex-col items-center gap-2.5 text-center">
                <BrandMark size="lg" :show-wordmark="false" />
                <Badge variant="outline" class="font-mono">Error {{ status }}</Badge>
                <CardTitle class="text-2xl">{{ title }}</CardTitle>
            </CardHeader>
            <CardContent>
                <p class="text-sm text-muted-foreground">{{ description }}</p>
            </CardContent>
            <CardFooter class="justify-center">
                <Button as-child>
                    <Link href="/dashboard" prefetch>
                        <ArrowLeft />
                        Back to Dashboard
                    </Link>
                </Button>
            </CardFooter>
        </Card>
    </main>
</template>
