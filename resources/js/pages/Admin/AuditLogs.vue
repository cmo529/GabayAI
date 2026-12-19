<script setup lang="ts">
import { Head, Link, router } from '@inertiajs/vue3';
import {
    AlertTriangle,
    ChevronDown,
    ChevronUp,
    Clock,
    History,
    RefreshCw,
    Search,
    Shield,
    User,
    X,
} from '@/components/icons';
import { computed, ref, watch } from 'vue';

import AdminNav from '@/components/AdminNav.vue';
import PaginationBar from '@/components/PaginationBar.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { formatDateTime, formatRelativeTime, summarizeUserAgent } from '@/lib/formatters';
import type {
    AuditActorSummary,
    AuditCategory,
    AuditLogFilters,
    AuditLogRow,
    AuditLogStats,
    AuditSeverity,
    PaginatedData,
} from '@/types/gabay';

const props = defineProps<{
    logs: PaginatedData<AuditLogRow>;
    stats: AuditLogStats;
    available_actions: string[];
    filtered_actor: AuditActorSummary | null;
    filters: AuditLogFilters;
}>();

const search = ref(props.filters.q);
const category = ref(props.filters.category || 'all');
const severity = ref(props.filters.severity || 'all');
const actionFilter = ref(props.filters.action || 'all');
const range = ref(props.filters.range || 'all');
const actorId = ref<number | null>(props.filters.actor_id);

const expandedIds = ref<number[]>([]);
const refreshing = ref(false);

watch(
    () => props.filters,
    (next) => {
        search.value = next.q;
        category.value = next.category || 'all';
        severity.value = next.severity || 'all';
        actionFilter.value = next.action || 'all';
        range.value = next.range || 'all';
        actorId.value = next.actor_id;
    },
);

const hasActiveFilters = computed(() =>
    Boolean(
        props.filters.q ||
        props.filters.category ||
        props.filters.severity ||
        props.filters.action ||
        props.filters.actor_id !== null ||
        (props.filters.range && props.filters.range !== 'all'),
    ),
);

function buildFilterQuery(): Record<string, string> {
    const query: Record<string, string> = {};
    if (search.value.trim()) query.q = search.value.trim();
    if (category.value && category.value !== 'all') query.category = category.value;
    if (severity.value && severity.value !== 'all') query.severity = severity.value;
    if (actionFilter.value && actionFilter.value !== 'all') query.action = actionFilter.value;
    if (range.value && range.value !== 'all') query.range = range.value;
    if (actorId.value !== null) query.actor_id = String(actorId.value);
    return query;
}

function applyFilters(): void {
    router.get('/admin/audit-logs', buildFilterQuery(), {
        preserveState: true,
        preserveScroll: true,
        replace: true,
    });
}

function handleCategoryChange(value: unknown): void {
    category.value = String(value || 'all');
    applyFilters();
}

function handleSeverityChange(value: unknown): void {
    severity.value = String(value || 'all');
    applyFilters();
}

function handleActionChange(value: unknown): void {
    actionFilter.value = String(value || 'all');
    applyFilters();
}

function handleRangeChange(value: unknown): void {
    range.value = String(value || 'all');
    applyFilters();
}

function clearActorFilter(): void {
    actorId.value = null;
    applyFilters();
}

function clearFilters(): void {
    search.value = '';
    category.value = 'all';
    severity.value = 'all';
    actionFilter.value = 'all';
    range.value = 'all';
    actorId.value = null;
    applyFilters();
}

function quickFilterFailedLogins(): void {
    actionFilter.value = 'auth.login_failed';
    range.value = '24h';
    applyFilters();
}

function refreshPage(): void {
    if (refreshing.value) return;
    refreshing.value = true;
    router.reload({
        onFinish: () => {
            refreshing.value = false;
        },
    });
}

function isExpanded(id: number): boolean {
    return expandedIds.value.includes(id);
}

function toggleExpanded(id: number): void {
    if (isExpanded(id)) {
        expandedIds.value = expandedIds.value.filter((item) => item !== id);
    } else {
        expandedIds.value = [...expandedIds.value, id];
    }
}

function severityVariant(sev: AuditSeverity): 'secondary' | 'warning' | 'destructive' {
    if (sev === 'critical') return 'destructive';
    if (sev === 'warning') return 'warning';
    return 'secondary';
}

function categoryVariant(cat: AuditCategory): 'tint' | 'info' | 'warning' | 'secondary' | 'outline' {
    if (cat === 'admin') return 'tint';
    if (cat === 'moderation') return 'warning';
    if (cat === 'auth') return 'info';
    if (cat === 'account') return 'secondary';
    return 'outline';
}

function formatMetadata(meta: Record<string, unknown> | null): string {
    if (!meta) return '';
    return JSON.stringify(meta, null, 2);
}
</script>

<template>
    <Head title="Admin — Audit Log" />

    <AdminNav
        active="audit-logs"
        description="Chronological security, authentication, moderation, and administrative audit trail."
    />

    <section
        class="mt-5 grid grid-cols-2 divide-y divide-border/80 overflow-hidden rounded-xl border border-border bg-card shadow-xs sm:grid-cols-4 sm:divide-x sm:divide-y-0"
    >
        <div class="flex items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
            <div>
                <p class="text-xs font-medium text-muted-foreground">Events (24h)</p>
                <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-foreground">
                    {{ stats.events_24h }}
                </p>
                <p class="mt-0.5 text-[11px] text-muted-foreground">{{ stats.total_events }} total logged</p>
            </div>
            <div
                class="flex size-9 shrink-0 items-center justify-center rounded-xl border border-accent-border bg-accent-tint text-primary"
            >
                <History class="size-4" />
            </div>
        </div>

        <button
            type="button"
            class="flex items-center justify-between gap-3 px-4 py-3.5 text-left transition-colors hover:bg-muted/30 sm:px-5"
            @click="quickFilterFailedLogins"
        >
            <div>
                <p class="text-xs font-medium text-muted-foreground">Failed Logins (24h)</p>
                <p
                    class="mt-1 font-mono text-2xl font-bold tabular-nums"
                    :class="stats.failed_logins_24h > 0 ? 'text-warning' : 'text-foreground'"
                >
                    {{ stats.failed_logins_24h }}
                </p>
                <p class="mt-0.5 text-[11px] text-muted-foreground">Click to filter</p>
            </div>
            <div
                class="flex size-9 shrink-0 items-center justify-center rounded-xl border border-warning-border bg-warning-subtle text-warning"
            >
                <AlertTriangle class="size-4" />
            </div>
        </button>

        <div class="flex items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
            <div>
                <p class="text-xs font-medium text-muted-foreground">Warnings &amp; Critical (24h)</p>
                <p
                    class="mt-1 font-mono text-2xl font-bold tabular-nums"
                    :class="stats.warning_and_critical_24h > 0 ? 'text-destructive' : 'text-foreground'"
                >
                    {{ stats.warning_and_critical_24h }}
                </p>
                <p class="mt-0.5 text-[11px] text-muted-foreground">elevated security events</p>
            </div>
            <div
                class="flex size-9 shrink-0 items-center justify-center rounded-xl border border-danger-border bg-danger-subtle text-destructive"
            >
                <Shield class="size-4" />
            </div>
        </div>

        <div class="flex items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
            <div>
                <p class="text-xs font-medium text-muted-foreground">Admin &amp; Mod (7d)</p>
                <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-primary">
                    {{ stats.admin_actions_7d }}
                </p>
                <p class="mt-0.5 text-[11px] text-muted-foreground">role, AI, and deck changes</p>
            </div>
            <div
                class="flex size-9 shrink-0 items-center justify-center rounded-xl border border-border bg-secondary text-foreground"
            >
                <Clock class="size-4" />
            </div>
        </div>
    </section>

    <section class="mt-5 flex flex-col gap-3">
        <div class="flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
            <form class="flex flex-1 items-center gap-2 lg:max-w-md" @submit.prevent="applyFilters">
                <div class="relative flex-1">
                    <Search
                        class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
                    />
                    <Input
                        v-model="search"
                        type="search"
                        placeholder="Search summary, actor, action, target, or IP…"
                        class="pl-9"
                        aria-label="Search audit log"
                    />
                </div>
                <Button type="submit" variant="outline" size="sm">Search</Button>
                <Button
                    v-if="hasActiveFilters"
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    aria-label="Clear filters"
                    @click="clearFilters"
                >
                    <X />
                </Button>
            </form>

            <div class="flex flex-wrap items-center gap-2">
                <Select :model-value="category" @update:model-value="handleCategoryChange">
                    <SelectTrigger class="h-8 w-36 text-xs" aria-label="Filter by category">
                        <SelectValue placeholder="All categories" />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectGroup>
                            <SelectItem value="all">All categories</SelectItem>
                            <SelectItem value="auth">Auth</SelectItem>
                            <SelectItem value="account">Account</SelectItem>
                            <SelectItem value="admin">Admin</SelectItem>
                            <SelectItem value="moderation">Moderation</SelectItem>
                            <SelectItem value="system">System</SelectItem>
                        </SelectGroup>
                    </SelectContent>
                </Select>

                <Select :model-value="severity" @update:model-value="handleSeverityChange">
                    <SelectTrigger class="h-8 w-32 text-xs" aria-label="Filter by severity">
                        <SelectValue placeholder="All severities" />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectGroup>
                            <SelectItem value="all">All severities</SelectItem>
                            <SelectItem value="info">Info</SelectItem>
                            <SelectItem value="warning">Warning</SelectItem>
                            <SelectItem value="critical">Critical</SelectItem>
                        </SelectGroup>
                    </SelectContent>
                </Select>

                <Select :model-value="actionFilter" @update:model-value="handleActionChange">
                    <SelectTrigger class="h-8 w-48 text-xs" aria-label="Filter by action">
                        <SelectValue placeholder="All actions" />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectGroup>
                            <SelectItem value="all">All actions</SelectItem>
                            <SelectItem v-for="act in available_actions" :key="act" :value="act">
                                {{ act }}
                            </SelectItem>
                        </SelectGroup>
                    </SelectContent>
                </Select>

                <Select :model-value="range" @update:model-value="handleRangeChange">
                    <SelectTrigger class="h-8 w-32 text-xs" aria-label="Filter by time range">
                        <SelectValue placeholder="All time" />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectGroup>
                            <SelectItem value="all">All time</SelectItem>
                            <SelectItem value="24h">Last 24 hours</SelectItem>
                            <SelectItem value="7d">Last 7 days</SelectItem>
                            <SelectItem value="30d">Last 30 days</SelectItem>
                        </SelectGroup>
                    </SelectContent>
                </Select>

                <Button type="button" variant="outline" size="sm" :disabled="refreshing" @click="refreshPage">
                    <RefreshCw :class="refreshing ? 'animate-spin' : ''" />
                    Refresh
                </Button>
            </div>
        </div>

        <div v-if="filtered_actor || filters.actor_id !== null" class="flex items-center gap-2">
            <Badge variant="tint" class="gap-1.5 py-1 text-xs">
                <User class="size-3" />
                <span v-if="filtered_actor"> Scoped to {{ filtered_actor.name }} ({{ filtered_actor.email }}) </span>
                <span v-else>Scoped to User #{{ filters.actor_id }}</span>
                <button
                    type="button"
                    class="ml-1 rounded-full p-0.5 hover:bg-background/60"
                    aria-label="Clear user scope"
                    @click="clearActorFilter"
                >
                    <X class="size-3" />
                </button>
            </Badge>
        </div>
    </section>

    <Card class="mt-4 overflow-hidden py-0 shadow-xs">
        <CardHeader class="border-b border-border/80 px-5 py-4">
            <div class="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between">
                <div>
                    <CardTitle class="text-base">Audit Trail</CardTitle>
                    <CardDescription class="text-xs">
                        Records logins, failed sign-ins, registrations, profile &amp; password changes, role updates,
                        session revocations, AI settings/cache changes, and deck moderation.
                    </CardDescription>
                </div>
                <span class="font-mono text-xs text-muted-foreground">
                    {{ logs.total }} matching event{{ logs.total === 1 ? '' : 's' }}
                </span>
            </div>
        </CardHeader>

        <CardContent class="p-0">
            <div v-if="logs.data.length === 0" class="px-6 py-12 text-center">
                <p class="text-sm font-medium text-foreground">No audit events match the active filters.</p>
                <p class="mt-1 text-xs text-muted-foreground">
                    Events appear automatically as users authenticate and administrators manage the system.
                </p>
                <Button
                    v-if="hasActiveFilters"
                    type="button"
                    variant="outline"
                    size="sm"
                    class="mt-4"
                    @click="clearFilters"
                >
                    Reset Filters
                </Button>
            </div>

            <div v-else class="overflow-x-auto">
                <table class="w-full text-left text-sm">
                    <thead class="border-b border-border bg-muted/40 text-xs font-medium text-muted-foreground">
                        <tr>
                            <th class="px-5 py-3">Time</th>
                            <th class="px-4 py-3">Severity / Category</th>
                            <th class="px-4 py-3">Actor</th>
                            <th class="px-4 py-3">Event &amp; Target</th>
                            <th class="px-4 py-3">Client</th>
                            <th class="px-5 py-3 text-right">Details</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-border/80">
                        <template v-for="entry in logs.data" :key="entry.id">
                            <tr class="transition-colors hover:bg-muted/25">
                                <td class="px-5 py-3.5 align-top whitespace-nowrap">
                                    <p
                                        class="text-xs font-medium text-foreground"
                                        :title="formatDateTime(entry.created_at)"
                                    >
                                        {{ formatRelativeTime(entry.created_at) }}
                                    </p>
                                    <p class="font-mono text-[11px] text-muted-foreground">#{{ entry.id }}</p>
                                </td>

                                <td class="px-4 py-3.5 align-top">
                                    <div class="flex flex-wrap items-center gap-1.5">
                                        <Badge :variant="severityVariant(entry.severity)" class="text-[10px] uppercase">
                                            {{ entry.severity }}
                                        </Badge>
                                        <Badge
                                            :variant="categoryVariant(entry.category)"
                                            class="text-[10px] capitalize"
                                        >
                                            {{ entry.category }}
                                        </Badge>
                                    </div>
                                </td>

                                <td class="px-4 py-3.5 align-top">
                                    <div v-if="entry.actor_id" class="min-w-0">
                                        <Link
                                            :href="`/admin/audit-logs?actor_id=${entry.actor_id}`"
                                            class="block truncate text-xs font-medium text-foreground hover:text-primary hover:underline"
                                        >
                                            {{ entry.actor_name ?? `User #${entry.actor_id}` }}
                                        </Link>
                                        <p v-if="entry.actor_email" class="truncate text-[11px] text-muted-foreground">
                                            {{ entry.actor_email }}
                                        </p>
                                    </div>
                                    <div v-else-if="entry.actor_email" class="min-w-0">
                                        <p class="text-xs font-medium text-foreground">Guest / Unauthenticated</p>
                                        <p class="truncate text-[11px] text-muted-foreground">
                                            {{ entry.actor_email }}
                                        </p>
                                    </div>
                                    <span v-else class="text-xs text-muted-foreground">System / CLI</span>
                                </td>

                                <td class="px-4 py-3.5 align-top">
                                    <div class="flex flex-col gap-1">
                                        <div class="flex flex-wrap items-center gap-1.5">
                                            <code
                                                class="rounded bg-secondary px-1.5 py-0.5 font-mono text-[11px] text-foreground"
                                            >
                                                {{ entry.action }}
                                            </code>
                                            <span
                                                v-if="entry.target_label"
                                                class="truncate text-[11px] text-muted-foreground"
                                            >
                                                → {{ entry.target_label }}
                                            </span>
                                        </div>
                                        <p class="text-xs text-foreground">{{ entry.summary }}</p>
                                    </div>
                                </td>

                                <td class="px-4 py-3.5 align-top">
                                    <p class="font-mono text-xs text-foreground">
                                        {{ entry.ip_address ?? '—' }}
                                    </p>
                                    <p
                                        v-if="entry.user_agent"
                                        class="max-w-40 truncate text-[11px] text-muted-foreground"
                                        :title="entry.user_agent"
                                    >
                                        {{ summarizeUserAgent(entry.user_agent) }}
                                    </p>
                                </td>

                                <td class="px-5 py-3.5 text-right align-top">
                                    <Button
                                        type="button"
                                        size="xs"
                                        variant="ghost"
                                        :aria-expanded="isExpanded(entry.id)"
                                        @click="toggleExpanded(entry.id)"
                                    >
                                        <ChevronUp v-if="isExpanded(entry.id)" />
                                        <ChevronDown v-else />
                                        {{ isExpanded(entry.id) ? 'Hide' : 'Details' }}
                                    </Button>
                                </td>
                            </tr>

                            <tr v-if="isExpanded(entry.id)" class="bg-muted/25">
                                <td colspan="6" class="px-5 py-3.5">
                                    <div class="grid gap-3 text-xs md:grid-cols-3">
                                        <div>
                                            <p class="font-medium text-muted-foreground">Timestamp</p>
                                            <p class="mt-0.5 font-mono text-foreground">
                                                {{ formatDateTime(entry.created_at) }} ({{ entry.created_at }})
                                            </p>
                                        </div>
                                        <div>
                                            <p class="font-medium text-muted-foreground">Target</p>
                                            <p class="mt-0.5 font-mono text-foreground">
                                                {{ entry.target_type ?? '—' }}
                                                <template v-if="entry.target_id"> #{{ entry.target_id }}</template>
                                                <template v-if="entry.target_label">
                                                    ({{ entry.target_label }})
                                                </template>
                                            </p>
                                        </div>
                                        <div>
                                            <p class="font-medium text-muted-foreground">User Agent</p>
                                            <p class="mt-0.5 break-all font-mono text-[11px] text-muted-foreground">
                                                {{ entry.user_agent ?? '—' }}
                                            </p>
                                        </div>
                                    </div>
                                    <div v-if="entry.metadata" class="mt-3">
                                        <p class="text-xs font-medium text-muted-foreground">Metadata</p>
                                        <pre
                                            class="mt-1 overflow-x-auto rounded-lg border border-border bg-card p-3 font-mono text-[11px] text-foreground"
                                            >{{ formatMetadata(entry.metadata) }}</pre>
                                    </div>
                                </td>
                            </tr>
                        </template>
                    </tbody>
                </table>
            </div>

            <PaginationBar :pagination="logs" noun="events" />
        </CardContent>
    </Card>
</template>
