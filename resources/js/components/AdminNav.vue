<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { Globe, History, Shield, Sparkles, Users } from '@/components/icons';

import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';

defineProps<{
    active: 'users' | 'audit-logs' | 'ai-settings';
    description: string;
}>();
</script>

<template>
    <div class="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
            <div class="flex items-center gap-2">
                <h1 class="text-2xl font-bold tracking-tight text-foreground">Admin Console</h1>
                <Badge variant="tint" class="text-xs">
                    <Shield class="size-3" />
                    Admin
                </Badge>
            </div>
            <p class="mt-0.5 text-sm text-muted-foreground">{{ description }}</p>
        </div>

        <Button as-child variant="outline" size="sm">
            <Link href="/community" prefetch>
                <Globe />
                Moderate Public Library
            </Link>
        </Button>
    </div>

    <nav aria-label="Admin sections" class="mt-4 flex flex-wrap items-center gap-1.5 border-b border-border pb-3">
        <Button
            as-child
            :variant="active === 'users' ? 'secondary' : 'ghost'"
            size="sm"
            :class="
                active === 'users'
                    ? 'border border-accent-border bg-accent-tint font-semibold text-foreground hover:bg-accent-tint/80'
                    : 'text-muted-foreground'
            "
        >
            <Link href="/admin/users" prefetch>
                <Users />
                Users &amp; Activity
            </Link>
        </Button>
        <Button
            as-child
            :variant="active === 'audit-logs' ? 'secondary' : 'ghost'"
            size="sm"
            :class="
                active === 'audit-logs'
                    ? 'border border-accent-border bg-accent-tint font-semibold text-foreground hover:bg-accent-tint/80'
                    : 'text-muted-foreground'
            "
        >
            <Link href="/admin/audit-logs" prefetch>
                <History />
                Audit Log
            </Link>
        </Button>
        <Button
            as-child
            :variant="active === 'ai-settings' ? 'secondary' : 'ghost'"
            size="sm"
            :class="
                active === 'ai-settings'
                    ? 'border border-accent-border bg-accent-tint font-semibold text-foreground hover:bg-accent-tint/80'
                    : 'text-muted-foreground'
            "
        >
            <Link href="/admin/ai-settings" prefetch>
                <Sparkles />
                AI Configuration
            </Link>
        </Button>
    </nav>
</template>
