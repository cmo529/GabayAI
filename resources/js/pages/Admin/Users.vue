<script setup lang="ts">
import { Head, Link, router, useForm, usePage } from '@inertiajs/vue3';
import {
    AlertCircle,
    Ban,
    Check,
    CheckCircle2,
    Clock,
    Copy,
    Eye,
    History,
    KeyRound,
    Layers,
    Loader2,
    LogOut,
    Monitor,
    RefreshCw,
    Search,
    Shield,
    User,
    UserCheck,
    UserPlus,
    Users,
    X,
} from '@/components/icons';
import { computed, onBeforeUnmount, ref, watch } from 'vue';

import AdminNav from '@/components/AdminNav.vue';
import PaginationBar from '@/components/PaginationBar.vue';
import {
    AlertDialog,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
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
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { useToast } from '@/composables/useToast';
import { extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';
import { readXsrfToken } from '@/lib/csrf';
import { formatDateTime, formatRelativeTime, formatShortDate, summarizeUserAgent } from '@/lib/formatters';
import type {
    AdminOverviewStats,
    AdminPasswordResetLinkResponse,
    AdminUserDetail,
    AdminUserFilters,
    AdminUserRow,
    AuditSeverity,
    AuthUser,
    PaginatedData,
    UserRole,
} from '@/types/gabay';

const props = defineProps<{
    users: PaginatedData<AdminUserRow>;
    stats: AdminOverviewStats;
    filters: AdminUserFilters;
}>();

const page = usePage<{
    auth?: { user: AuthUser | null };
}>();

const { notifyApiError, toastSuccess } = useToast();

const currentUserId = computed(() => page.props.auth?.user?.id ?? null);
const updatingUserId = ref<number | null>(null);
const revokingUser = ref<AdminUserRow | null>(null);
const revokingSessions = ref(false);
const refreshing = ref(false);

const createUserOpen = ref(false);
const createUserForm = useForm<{
    name: string;
    email: string;
    role: UserRole;
    password: string;
    password_confirmation: string;
}>({
    name: '',
    email: '',
    role: 'user',
    password: '',
    password_confirmation: '',
});

const suspendingUser = ref<AdminUserRow | null>(null);
const suspendForm = useForm<{ reason: string }>({ reason: '' });
const unsuspendingUserId = ref<number | null>(null);

const generatingResetForId = ref<number | null>(null);
const resetLinkResult = ref<AdminPasswordResetLinkResponse | null>(null);
const copiedResetLink = ref(false);

const search = ref(props.filters.q);
const roleFilter = ref(props.filters.role || 'all');
const statusFilter = ref(props.filters.status || 'all');
const sort = ref(props.filters.sort || 'last_active');

const inspectedUser = ref<AdminUserRow | null>(null);
const userDetail = ref<AdminUserDetail | null>(null);
const loadingDetail = ref(false);
const detailError = ref<string | null>(null);
let detailAbortController: AbortController | null = null;

watch(
    () => props.filters,
    (next) => {
        search.value = next.q;
        roleFilter.value = next.role || 'all';
        statusFilter.value = next.status || 'all';
        sort.value = next.sort || 'last_active';
    },
);

onBeforeUnmount(() => {
    detailAbortController?.abort();
    detailAbortController = null;
});

const hasActiveFilters = computed(() =>
    Boolean(
        props.filters.q ||
        props.filters.role ||
        props.filters.status ||
        (props.filters.sort && props.filters.sort !== 'last_active'),
    ),
);

function buildFilterQuery(): Record<string, string> {
    const query: Record<string, string> = {};
    if (search.value.trim()) {
        query.q = search.value.trim();
    }
    if (roleFilter.value && roleFilter.value !== 'all') {
        query.role = roleFilter.value;
    }
    if (statusFilter.value && statusFilter.value !== 'all') {
        query.status = statusFilter.value;
    }
    if (sort.value && sort.value !== 'last_active') {
        query.sort = sort.value;
    }
    return query;
}

function applyFilters(): void {
    router.get('/admin/users', buildFilterQuery(), {
        preserveState: true,
        preserveScroll: true,
        replace: true,
    });
}

function handleRoleFilterChange(value: unknown): void {
    roleFilter.value = String(value || 'all');
    applyFilters();
}

function handleStatusFilterChange(value: unknown): void {
    statusFilter.value = String(value || 'all');
    applyFilters();
}

function handleSortChange(value: unknown): void {
    sort.value = String(value || 'last_active');
    applyFilters();
}

function clearFilters(): void {
    search.value = '';
    roleFilter.value = 'all';
    statusFilter.value = 'all';
    sort.value = 'last_active';
    applyFilters();
}

function refreshPage(): void {
    if (refreshing.value) return;
    refreshing.value = true;
    router.reload({
        onFinish: () => {
            refreshing.value = false;
            if (inspectedUser.value) {
                void loadUserDetail(inspectedUser.value.id);
            }
        },
    });
}

function toggleRole(row: AdminUserRow): void {
    if (updatingUserId.value !== null || row.id === currentUserId.value) return;
    const nextRole: UserRole = row.role === 'admin' ? 'user' : 'admin';
    updatingUserId.value = row.id;
    router.patch(
        `/admin/users/${row.id}/role`,
        { role: nextRole },
        {
            preserveScroll: true,
            onSuccess: () => {
                if (inspectedUser.value?.id === row.id) {
                    void loadUserDetail(row.id);
                }
            },
            onFinish: () => {
                updatingUserId.value = null;
            },
        },
    );
}

async function openInspect(row: AdminUserRow): Promise<void> {
    inspectedUser.value = row;
    await loadUserDetail(row.id);
}

async function loadUserDetail(userId: number): Promise<void> {
    detailAbortController?.abort();
    const controller = new AbortController();
    detailAbortController = controller;
    loadingDetail.value = true;
    detailError.value = null;
    userDetail.value = null;

    try {
        const response = await fetch(`/admin/users/${userId}`, {
            headers: { Accept: 'application/json' },
            signal: controller.signal,
        });

        if (!response.ok) {
            detailError.value = await extractResponseErrorMessage(response, 'Failed to load user details.');
            return;
        }

        const payload = (await response.json()) as AdminUserDetail;
        if (controller.signal.aborted) return;
        userDetail.value = payload;
        inspectedUser.value = payload.user;
    } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') {
            return;
        }
        detailError.value = parseUnknownErrorMessage(err, 'Failed to load user details.');
    } finally {
        if (detailAbortController === controller) {
            detailAbortController = null;
            loadingDetail.value = false;
        }
    }
}

function handleSheetOpenChange(open: boolean): void {
    if (!open) {
        detailAbortController?.abort();
        detailAbortController = null;
        inspectedUser.value = null;
        userDetail.value = null;
        detailError.value = null;
    }
}

function handleRevokeDialogChange(open: boolean): void {
    if (!open && !revokingSessions.value) {
        revokingUser.value = null;
    }
}

function confirmRevokeSessions(): void {
    if (!revokingUser.value || revokingSessions.value) return;
    const targetId = revokingUser.value.id;
    revokingSessions.value = true;

    router.delete(`/admin/users/${targetId}/sessions`, {
        preserveScroll: true,
        onSuccess: () => {
            if (inspectedUser.value?.id === targetId) {
                void loadUserDetail(targetId);
            }
        },
        onError: (errors) => {
            const first = Object.values(errors)[0];
            if (typeof first === 'string' && first) {
                notifyApiError(first, { fallbackTitle: 'Unable to revoke sessions' });
            }
        },
        onFinish: () => {
            revokingSessions.value = false;
            revokingUser.value = null;
        },
    });
}

function openCreateUserDialog(): void {
    createUserForm.clearErrors();
    createUserForm.reset();
    createUserOpen.value = true;
}

function handleCreateUserDialogChange(open: boolean): void {
    if (!open && createUserForm.processing) return;
    createUserOpen.value = open;
    if (!open) {
        createUserForm.clearErrors();
    }
}

function submitCreateUser(): void {
    createUserForm.post('/admin/users', {
        preserveScroll: true,
        onSuccess: () => {
            createUserForm.reset();
            createUserOpen.value = false;
        },
        onError: () => {
            createUserForm.reset('password', 'password_confirmation');
        },
    });
}

function openSuspendDialog(row: AdminUserRow): void {
    suspendForm.clearErrors();
    suspendForm.reason = '';
    suspendingUser.value = row;
}

function handleSuspendDialogChange(open: boolean): void {
    if (!open && !suspendForm.processing) {
        suspendingUser.value = null;
        suspendForm.clearErrors();
    }
}

function submitSuspendUser(): void {
    if (!suspendingUser.value) return;
    const targetId = suspendingUser.value.id;
    suspendForm.post(`/admin/users/${targetId}/suspension`, {
        preserveScroll: true,
        onSuccess: () => {
            suspendingUser.value = null;
            suspendForm.reset();
            if (inspectedUser.value?.id === targetId) {
                void loadUserDetail(targetId);
            }
        },
    });
}

function unsuspendUser(row: AdminUserRow): void {
    if (unsuspendingUserId.value !== null) return;
    unsuspendingUserId.value = row.id;
    router.delete(`/admin/users/${row.id}/suspension`, {
        preserveScroll: true,
        onSuccess: () => {
            if (inspectedUser.value?.id === row.id) {
                void loadUserDetail(row.id);
            }
        },
        onFinish: () => {
            unsuspendingUserId.value = null;
        },
    });
}

async function generateResetLink(row: AdminUserRow): Promise<void> {
    if (generatingResetForId.value !== null) return;
    generatingResetForId.value = row.id;
    copiedResetLink.value = false;

    try {
        const res = await fetch(`/admin/users/${row.id}/password-reset-link`, {
            method: 'POST',
            headers: {
                Accept: 'application/json',
                'X-XSRF-TOKEN': readXsrfToken(),
            },
        });
        if (!res.ok) {
            throw new Error(await extractResponseErrorMessage(res, 'Could not generate reset link.'));
        }
        const payload = (await res.json()) as AdminPasswordResetLinkResponse;
        const resolvedUrl =
            typeof window !== 'undefined' && payload.reset_path
                ? `${window.location.origin}${payload.reset_path}`
                : payload.reset_url;
        resetLinkResult.value = {
            ...payload,
            reset_url: resolvedUrl,
        };
    } catch (err) {
        notifyApiError(parseUnknownErrorMessage(err, 'Could not generate reset link.'), {
            fallbackTitle: 'Reset link failed',
        });
    } finally {
        generatingResetForId.value = null;
    }
}

async function copyResetUrl(): Promise<void> {
    if (!resetLinkResult.value || typeof navigator === 'undefined' || !navigator.clipboard) return;
    try {
        await navigator.clipboard.writeText(resetLinkResult.value.reset_url);
        copiedResetLink.value = true;
        toastSuccess('Reset link copied to clipboard.');
    } catch {
        notifyApiError('Could not copy automatically. Please select and copy the link manually.');
    }
}

function statusBadge(row: AdminUserRow): {
    label: string;
    variant: 'destructive' | 'success' | 'info' | 'secondary' | 'outline';
} {
    if (row.is_suspended) {
        return { label: 'Suspended', variant: 'destructive' };
    }
    if (row.is_online) {
        return { label: 'Online', variant: 'success' };
    }
    if (row.is_logged_in) {
        return { label: 'Logged in', variant: 'info' };
    }
    if (row.last_login_at) {
        return { label: 'Offline', variant: 'secondary' };
    }
    return { label: 'Never signed in', variant: 'outline' };
}

function severityVariant(severity: AuditSeverity): 'secondary' | 'warning' | 'destructive' {
    if (severity === 'critical') return 'destructive';
    if (severity === 'warning') return 'warning';
    return 'secondary';
}
</script>

<template>
    <Head title="Admin — Users & Activity" />

    <AdminNav
        active="users"
        description="Monitor logged-in sessions, inspect user activity, manage roles, and audit account events."
    />

    <section
        class="mt-5 grid grid-cols-2 divide-y divide-border/80 overflow-hidden rounded-xl border border-border bg-card shadow-xs sm:grid-cols-3 lg:grid-cols-5 lg:divide-x lg:divide-y-0"
    >
        <div class="flex items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
            <div>
                <p class="text-xs font-medium text-muted-foreground">Total Users</p>
                <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-foreground">
                    {{ stats.total_users }}
                </p>
                <p class="mt-0.5 text-[11px] text-muted-foreground">
                    {{ stats.admin_count }} admin(s)
                    <template v-if="stats.suspended_users > 0"> · {{ stats.suspended_users }} suspended</template>
                </p>
            </div>
            <div
                class="flex size-9 shrink-0 items-center justify-center rounded-xl border border-accent-border bg-accent-tint text-primary"
            >
                <Users class="size-4" />
            </div>
        </div>

        <div class="flex items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
            <div>
                <p class="text-xs font-medium text-muted-foreground">Logged In Now</p>
                <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-success">
                    {{ stats.logged_in_users }}
                </p>
                <p class="mt-0.5 text-[11px] text-muted-foreground">
                    {{ stats.online_users }} online · {{ stats.active_sessions_count }} session(s)
                </p>
            </div>
            <div
                class="flex size-9 shrink-0 items-center justify-center rounded-xl border border-success-border bg-success-subtle text-success"
            >
                <Monitor class="size-4" />
            </div>
        </div>

        <div class="flex items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
            <div>
                <p class="text-xs font-medium text-muted-foreground">Active (24h)</p>
                <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-foreground">
                    {{ stats.active_last_24h }}
                </p>
                <p class="mt-0.5 text-[11px] text-muted-foreground">seen in last 24 hours</p>
            </div>
            <div
                class="flex size-9 shrink-0 items-center justify-center rounded-xl border border-border bg-secondary text-foreground"
            >
                <Clock class="size-4" />
            </div>
        </div>

        <div class="flex items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
            <div>
                <p class="text-xs font-medium text-muted-foreground">Study Decks</p>
                <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-foreground">
                    {{ stats.total_decks }}
                </p>
                <p class="mt-0.5 text-[11px] text-muted-foreground">{{ stats.public_decks_count }} public</p>
            </div>
            <div
                class="flex size-9 shrink-0 items-center justify-center rounded-xl border border-info-border bg-info-subtle text-info"
            >
                <Layers class="size-4" />
            </div>
        </div>

        <Link
            href="/admin/audit-logs?range=24h"
            class="col-span-2 flex items-center justify-between gap-3 px-4 py-3.5 transition-colors hover:bg-muted/30 sm:col-span-1 sm:px-5"
        >
            <div>
                <p class="text-xs font-medium text-muted-foreground">Audit Events (24h)</p>
                <p class="mt-1 font-mono text-2xl font-bold tabular-nums text-primary">
                    {{ stats.audit_events_24h }}
                </p>
                <p class="mt-0.5 text-[11px] text-primary">Open audit log →</p>
            </div>
            <div
                class="flex size-9 shrink-0 items-center justify-center rounded-xl border border-accent-border bg-accent-tint text-primary"
            >
                <History class="size-4" />
            </div>
        </Link>
    </section>

    <section class="mt-5 flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
        <form class="flex flex-1 items-center gap-2 lg:max-w-md" @submit.prevent="applyFilters">
            <div class="relative flex-1">
                <Search
                    class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
                />
                <Input
                    v-model="search"
                    type="search"
                    placeholder="Search users by name or email…"
                    class="pl-9"
                    aria-label="Search users"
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
            <Select :model-value="statusFilter" @update:model-value="handleStatusFilterChange">
                <SelectTrigger class="h-8 w-40 text-xs" aria-label="Filter by session status">
                    <SelectValue placeholder="All statuses" />
                </SelectTrigger>
                <SelectContent>
                    <SelectGroup>
                        <SelectItem value="all">All statuses</SelectItem>
                        <SelectItem value="logged_in">Logged in</SelectItem>
                        <SelectItem value="online">Online now</SelectItem>
                        <SelectItem value="offline">Offline</SelectItem>
                        <SelectItem value="never_logged_in">Never signed in</SelectItem>
                        <SelectItem value="suspended">Suspended</SelectItem>
                    </SelectGroup>
                </SelectContent>
            </Select>

            <Select :model-value="roleFilter" @update:model-value="handleRoleFilterChange">
                <SelectTrigger class="h-8 w-32 text-xs" aria-label="Filter by role">
                    <SelectValue placeholder="All roles" />
                </SelectTrigger>
                <SelectContent>
                    <SelectGroup>
                        <SelectItem value="all">All roles</SelectItem>
                        <SelectItem value="admin">Admins</SelectItem>
                        <SelectItem value="user">Users</SelectItem>
                    </SelectGroup>
                </SelectContent>
            </Select>

            <Select :model-value="sort" @update:model-value="handleSortChange">
                <SelectTrigger class="h-8 w-40 text-xs" aria-label="Sort users">
                    <SelectValue placeholder="Sort by" />
                </SelectTrigger>
                <SelectContent>
                    <SelectGroup>
                        <SelectItem value="last_active">Last active</SelectItem>
                        <SelectItem value="last_login">Last login</SelectItem>
                        <SelectItem value="newest">Newest joined</SelectItem>
                        <SelectItem value="oldest">Oldest joined</SelectItem>
                        <SelectItem value="name">Name (A–Z)</SelectItem>
                        <SelectItem value="decks">Most decks</SelectItem>
                    </SelectGroup>
                </SelectContent>
            </Select>

            <Button type="button" variant="outline" size="sm" :disabled="refreshing" @click="refreshPage">
                <RefreshCw :class="refreshing ? 'animate-spin' : ''" />
                Refresh
            </Button>

            <Button type="button" size="sm" @click="openCreateUserDialog">
                <UserPlus />
                Create User
            </Button>
        </div>
    </section>

    <Card class="mt-4 overflow-hidden py-0 shadow-xs">
        <CardHeader class="border-b border-border/80 px-5 py-4">
            <div class="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between">
                <div>
                    <CardTitle class="text-base">Accounts, Sessions &amp; Activity</CardTitle>
                    <CardDescription class="text-xs">
                        Online = active within the last 5 minutes. Logged in = has an active non-expired session.
                        Private decks stay strictly hidden from admins.
                    </CardDescription>
                </div>
                <span class="font-mono text-xs text-muted-foreground">
                    {{ users.total }} matching account{{ users.total === 1 ? '' : 's' }}
                </span>
            </div>
        </CardHeader>

        <CardContent class="p-0">
            <div v-if="users.data.length === 0" class="px-6 py-12 text-center">
                <p class="text-sm font-medium text-foreground">No user accounts match the active filters.</p>
                <p class="mt-1 text-xs text-muted-foreground">Try clearing your search or status filter.</p>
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
                            <th class="px-5 py-3">User</th>
                            <th class="px-4 py-3">Status</th>
                            <th class="px-4 py-3">Role</th>
                            <th class="px-4 py-3">Last Login</th>
                            <th class="px-4 py-3">Last Active</th>
                            <th class="px-4 py-3">Activity</th>
                            <th class="px-4 py-3">Joined</th>
                            <th class="px-5 py-3 text-right">Actions</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-border/80">
                        <tr v-for="row in users.data" :key="row.id" class="transition-colors hover:bg-muted/25">
                            <td class="px-5 py-3.5">
                                <div class="flex items-center gap-2.5">
                                    <div class="relative shrink-0">
                                        <div
                                            class="flex size-8 items-center justify-center rounded-full border border-border bg-secondary text-xs font-semibold text-foreground"
                                        >
                                            <Shield v-if="row.role === 'admin'" class="size-3.5 text-primary" />
                                            <User v-else class="size-3.5 text-muted-foreground" />
                                        </div>
                                        <span
                                            v-if="row.is_online || row.is_logged_in"
                                            class="absolute -right-0.5 -bottom-0.5 size-2.5 rounded-full ring-2 ring-card"
                                            :class="row.is_online ? 'bg-success' : 'bg-info'"
                                            :title="row.is_online ? 'Online now' : 'Logged in'"
                                        />
                                    </div>
                                    <div class="min-w-0">
                                        <div class="flex items-center gap-1.5">
                                            <p class="truncate font-medium text-foreground">
                                                {{ row.name }}
                                            </p>
                                            <span
                                                v-if="row.id === currentUserId"
                                                class="text-[11px] font-normal text-muted-foreground"
                                            >
                                                (you)
                                            </span>
                                            <CheckCircle2
                                                v-if="row.email_verified"
                                                class="size-3 shrink-0 text-success"
                                                title="Email verified"
                                            />
                                        </div>
                                        <p class="truncate text-xs text-muted-foreground">{{ row.email }}</p>
                                    </div>
                                </div>
                            </td>

                            <td class="px-4 py-3.5">
                                <div class="flex flex-col items-start gap-1">
                                    <Badge
                                        :variant="statusBadge(row).variant"
                                        class="text-[11px]"
                                        :title="row.suspended_reason ?? undefined"
                                    >
                                        {{ statusBadge(row).label }}
                                    </Badge>
                                    <span
                                        v-if="row.active_sessions_count > 0"
                                        class="font-mono text-[11px] text-muted-foreground"
                                    >
                                        {{ row.active_sessions_count }} session{{
                                            row.active_sessions_count === 1 ? '' : 's'
                                        }}
                                    </span>
                                </div>
                            </td>

                            <td class="px-4 py-3.5">
                                <Badge :variant="row.role === 'admin' ? 'tint' : 'secondary'" class="capitalize">
                                    {{ row.role }}
                                </Badge>
                            </td>

                            <td class="px-4 py-3.5">
                                <div class="flex flex-col">
                                    <span
                                        class="text-xs font-medium text-foreground"
                                        :title="formatDateTime(row.last_login_at)"
                                    >
                                        {{ formatRelativeTime(row.last_login_at) }}
                                    </span>
                                    <span class="font-mono text-[11px] text-muted-foreground">
                                        {{ row.login_count }} login{{ row.login_count === 1 ? '' : 's' }}
                                        <template v-if="row.last_login_ip"> · {{ row.last_login_ip }}</template>
                                    </span>
                                </div>
                            </td>

                            <td class="px-4 py-3.5">
                                <div class="flex flex-col">
                                    <span
                                        class="text-xs font-medium text-foreground"
                                        :title="formatDateTime(row.last_active_at)"
                                    >
                                        {{ formatRelativeTime(row.last_active_at) }}
                                    </span>
                                    <span
                                        v-if="row.last_user_agent"
                                        class="max-w-36 truncate text-[11px] text-muted-foreground"
                                        :title="row.last_user_agent"
                                    >
                                        {{ summarizeUserAgent(row.last_user_agent) }}
                                    </span>
                                </div>
                            </td>

                            <td class="px-4 py-3.5">
                                <div class="flex flex-col font-mono text-[11px] text-muted-foreground">
                                    <span class="text-foreground">
                                        {{ row.decks_count }} deck{{ row.decks_count === 1 ? '' : 's' }}
                                        <span class="text-muted-foreground">({{ row.public_decks_count }} pub)</span>
                                    </span>
                                    <span>{{ row.reviews_count }} rev · {{ row.quizzes_count }} quiz</span>
                                </div>
                            </td>

                            <td class="px-4 py-3.5 text-xs text-muted-foreground">
                                {{ formatShortDate(row.created_at) }}
                            </td>

                            <td class="px-5 py-3.5 text-right">
                                <div class="inline-flex flex-wrap items-center justify-end gap-1.5">
                                    <Button
                                        type="button"
                                        size="xs"
                                        variant="outline"
                                        :aria-label="`Inspect ${row.name}`"
                                        @click="openInspect(row)"
                                    >
                                        <Eye />
                                        Inspect
                                    </Button>

                                    <Button
                                        v-if="row.id !== currentUserId"
                                        type="button"
                                        size="xs"
                                        :variant="row.role === 'admin' ? 'outline' : 'secondary'"
                                        :disabled="updatingUserId === row.id"
                                        @click="toggleRole(row)"
                                    >
                                        <Loader2 v-if="updatingUserId === row.id" class="animate-spin" />
                                        {{ row.role === 'admin' ? 'Set as User' : 'Make Admin' }}
                                    </Button>

                                    <Button
                                        type="button"
                                        size="xs"
                                        variant="outline"
                                        :disabled="generatingResetForId === row.id"
                                        title="Generate one-time password reset link"
                                        @click="generateResetLink(row)"
                                    >
                                        <Loader2 v-if="generatingResetForId === row.id" class="animate-spin" />
                                        <KeyRound v-else />
                                        Reset Link
                                    </Button>

                                    <Button
                                        v-if="row.id !== currentUserId && !row.is_suspended"
                                        type="button"
                                        size="xs"
                                        variant="ghost"
                                        class="text-destructive hover:text-destructive"
                                        title="Suspend account and end active sessions"
                                        @click="openSuspendDialog(row)"
                                    >
                                        <Ban />
                                        Suspend
                                    </Button>

                                    <Button
                                        v-else-if="row.id !== currentUserId && row.is_suspended"
                                        type="button"
                                        size="xs"
                                        variant="outline"
                                        :disabled="unsuspendingUserId === row.id"
                                        @click="unsuspendUser(row)"
                                    >
                                        <Loader2 v-if="unsuspendingUserId === row.id" class="animate-spin" />
                                        <UserCheck v-else />
                                        Unsuspend
                                    </Button>

                                    <Button
                                        v-if="row.id !== currentUserId && row.is_logged_in"
                                        type="button"
                                        size="xs"
                                        variant="ghost"
                                        class="text-destructive hover:text-destructive"
                                        title="Force sign out across all sessions"
                                        @click="revokingUser = row"
                                    >
                                        <LogOut />
                                        Sign out
                                    </Button>
                                </div>
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>

            <PaginationBar :pagination="users" noun="accounts" />
        </CardContent>
    </Card>

    <Sheet :open="inspectedUser !== null" @update:open="handleSheetOpenChange">
        <SheetContent class="w-full overflow-y-auto sm:max-w-lg">
            <SheetHeader v-if="inspectedUser" class="border-b border-border pb-4">
                <div class="flex items-center gap-2.5 pr-6">
                    <div
                        class="flex size-10 shrink-0 items-center justify-center rounded-full border border-border bg-secondary"
                    >
                        <Shield v-if="inspectedUser.role === 'admin'" class="size-4 text-primary" />
                        <User v-else class="size-4 text-muted-foreground" />
                    </div>
                    <div class="min-w-0">
                        <SheetTitle class="flex flex-wrap items-center gap-2 truncate">
                            {{ inspectedUser.name }}
                            <Badge :variant="inspectedUser.role === 'admin' ? 'tint' : 'secondary'" class="capitalize">
                                {{ inspectedUser.role }}
                            </Badge>
                            <Badge :variant="statusBadge(inspectedUser).variant">
                                {{ statusBadge(inspectedUser).label }}
                            </Badge>
                        </SheetTitle>
                        <SheetDescription class="truncate text-xs">
                            {{ inspectedUser.email }} · Account #{{ inspectedUser.id }}
                        </SheetDescription>
                    </div>
                </div>
            </SheetHeader>

            <div
                v-if="loadingDetail"
                class="flex items-center justify-center gap-2 py-12 text-sm text-muted-foreground"
            >
                <Loader2 class="size-4 animate-spin" />
                Loading session and audit details…
            </div>

            <div
                v-else-if="detailError"
                class="m-4 flex items-start gap-2 rounded-lg border border-danger-border bg-danger-subtle p-3 text-xs text-destructive"
            >
                <AlertCircle class="mt-0.5 size-4 shrink-0" />
                <span>{{ detailError }}</span>
            </div>

            <div v-else-if="userDetail" class="flex flex-col gap-6 px-4 pb-6">
                <section class="grid grid-cols-2 gap-2.5 text-xs">
                    <div class="rounded-lg border border-border bg-muted/35 p-3">
                        <p class="text-muted-foreground">Last Login</p>
                        <p class="mt-1 font-medium text-foreground">
                            {{ formatDateTime(userDetail.user.last_login_at) }}
                        </p>
                        <p class="mt-0.5 font-mono text-[11px] text-muted-foreground">
                            {{ userDetail.user.login_count }} total ·
                            {{ userDetail.user.last_login_ip ?? 'No IP recorded' }}
                        </p>
                    </div>
                    <div class="rounded-lg border border-border bg-muted/35 p-3">
                        <p class="text-muted-foreground">Last Active</p>
                        <p class="mt-1 font-medium text-foreground">
                            {{ formatDateTime(userDetail.user.last_active_at) }}
                        </p>
                        <p class="mt-0.5 text-[11px] text-muted-foreground">
                            Joined {{ formatShortDate(userDetail.user.created_at) }}
                        </p>
                    </div>
                    <div class="rounded-lg border border-border bg-muted/35 p-3">
                        <p class="text-muted-foreground">Decks</p>
                        <p class="mt-1 font-mono text-sm font-semibold text-foreground">
                            {{ userDetail.user.decks_count }}
                            <span class="text-xs font-normal text-muted-foreground">
                                ({{ userDetail.user.public_decks_count }} public)
                            </span>
                        </p>
                    </div>
                    <div class="rounded-lg border border-border bg-muted/35 p-3">
                        <p class="text-muted-foreground">Study Output</p>
                        <p class="mt-1 font-mono text-sm font-semibold text-foreground">
                            {{ userDetail.user.reviews_count }} rev · {{ userDetail.user.quizzes_count }} quiz
                        </p>
                    </div>
                </section>

                <section class="flex flex-col gap-2.5">
                    <div class="flex items-center justify-between gap-2">
                        <h3 class="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
                            Active Sessions ({{ userDetail.active_sessions.length }})
                        </h3>
                        <Button
                            v-if="userDetail.user.id !== currentUserId && userDetail.active_sessions.length > 0"
                            type="button"
                            size="xs"
                            variant="destructive"
                            @click="revokingUser = userDetail.user"
                        >
                            <LogOut />
                            Force sign out all
                        </Button>
                    </div>

                    <div
                        v-if="userDetail.active_sessions.length === 0"
                        class="rounded-lg border border-dashed border-border p-3 text-xs text-muted-foreground"
                    >
                        No active database sessions for this user.
                    </div>

                    <div v-else class="flex flex-col gap-2">
                        <div
                            v-for="(session, idx) in userDetail.active_sessions"
                            :key="`${session.session_hint}-${idx}`"
                            class="flex items-start justify-between gap-2 rounded-lg border border-border bg-card p-3 text-xs"
                        >
                            <div class="min-w-0">
                                <p class="font-medium text-foreground">
                                    {{ summarizeUserAgent(session.user_agent) }}
                                </p>
                                <p class="mt-0.5 font-mono text-[11px] text-muted-foreground">
                                    IP: {{ session.ip_address ?? 'unknown' }} · ID: {{ session.session_hint }}…
                                </p>
                            </div>
                            <span
                                class="shrink-0 text-[11px] text-muted-foreground"
                                :title="formatDateTime(session.last_activity)"
                            >
                                {{ formatRelativeTime(session.last_activity) }}
                            </span>
                        </div>
                    </div>
                </section>

                <section class="flex flex-col gap-2.5">
                    <div class="flex items-center justify-between gap-2">
                        <h3 class="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
                            Recent Audit Activity
                        </h3>
                        <Button as-child size="xs" variant="ghost">
                            <Link :href="`/admin/audit-logs?actor_id=${userDetail.user.id}`"> Full audit trail → </Link>
                        </Button>
                    </div>

                    <div
                        v-if="userDetail.recent_audit_logs.length === 0"
                        class="rounded-lg border border-dashed border-border p-3 text-xs text-muted-foreground"
                    >
                        No audit log events recorded for this user yet.
                    </div>

                    <div v-else class="flex flex-col gap-2">
                        <div
                            v-for="entry in userDetail.recent_audit_logs"
                            :key="entry.id"
                            class="rounded-lg border border-border bg-card p-3 text-xs"
                        >
                            <div class="flex items-center justify-between gap-2">
                                <div class="flex items-center gap-1.5">
                                    <Badge :variant="severityVariant(entry.severity)" class="text-[10px] uppercase">
                                        {{ entry.severity }}
                                    </Badge>
                                    <code class="font-mono text-[11px] text-muted-foreground">{{ entry.action }}</code>
                                </div>
                                <span
                                    class="shrink-0 text-[11px] text-muted-foreground"
                                    :title="formatDateTime(entry.created_at)"
                                >
                                    {{ formatRelativeTime(entry.created_at) }}
                                </span>
                            </div>
                            <p class="mt-1.5 text-foreground">{{ entry.summary }}</p>
                            <p v-if="entry.ip_address" class="mt-1 font-mono text-[11px] text-muted-foreground">
                                IP {{ entry.ip_address }}
                            </p>
                        </div>
                    </div>
                </section>
            </div>
        </SheetContent>
    </Sheet>

    <AlertDialog :open="revokingUser !== null" @update:open="handleRevokeDialogChange">
        <AlertDialogContent>
            <AlertDialogHeader>
                <AlertDialogTitle>Force sign out user?</AlertDialogTitle>
                <AlertDialogDescription>
                    This will immediately terminate all active sessions and invalidate remember-me tokens for
                    <strong class="text-foreground">{{ revokingUser?.name }}</strong>
                    ({{ revokingUser?.email }}).
                </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
                <AlertDialogCancel :disabled="revokingSessions">Cancel</AlertDialogCancel>
                <Button type="button" variant="destructive" :disabled="revokingSessions" @click="confirmRevokeSessions">
                    <Loader2 v-if="revokingSessions" class="animate-spin" />
                    {{ revokingSessions ? 'Signing out…' : 'Force Sign Out' }}
                </Button>
            </AlertDialogFooter>
        </AlertDialogContent>
    </AlertDialog>

    <!-- Create User Dialog -->
    <Dialog :open="createUserOpen" @update:open="handleCreateUserDialogChange">
        <DialogContent class="sm:max-w-md">
            <DialogHeader>
                <DialogTitle>Create user account</DialogTitle>
                <DialogDescription>
                    Provision an account immediately without requiring self-registration.
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submitCreateUser">
                <div class="flex flex-col gap-1.5">
                    <Label for="admin-create-name">Display Name</Label>
                    <Input
                        id="admin-create-name"
                        v-model="createUserForm.name"
                        type="text"
                        required
                        maxlength="120"
                        :aria-invalid="Boolean(createUserForm.errors.name)"
                    />
                    <p v-if="createUserForm.errors.name" class="text-xs text-destructive">
                        {{ createUserForm.errors.name }}
                    </p>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label for="admin-create-email">Email</Label>
                    <Input
                        id="admin-create-email"
                        v-model="createUserForm.email"
                        type="email"
                        required
                        maxlength="255"
                        :aria-invalid="Boolean(createUserForm.errors.email)"
                    />
                    <p v-if="createUserForm.errors.email" class="text-xs text-destructive">
                        {{ createUserForm.errors.email }}
                    </p>
                </div>

                <div class="flex flex-col gap-1.5">
                    <Label for="admin-create-role">Role</Label>
                    <Select v-model="createUserForm.role">
                        <SelectTrigger id="admin-create-role">
                            <SelectValue placeholder="Select role" />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectGroup>
                                <SelectItem value="user">User</SelectItem>
                                <SelectItem value="admin">Admin</SelectItem>
                            </SelectGroup>
                        </SelectContent>
                    </Select>
                    <p v-if="createUserForm.errors.role" class="text-xs text-destructive">
                        {{ createUserForm.errors.role }}
                    </p>
                </div>

                <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <div class="flex flex-col gap-1.5">
                        <Label for="admin-create-password">Temporary Password</Label>
                        <Input
                            id="admin-create-password"
                            v-model="createUserForm.password"
                            type="password"
                            required
                            autocomplete="new-password"
                            :aria-invalid="Boolean(createUserForm.errors.password)"
                        />
                    </div>
                    <div class="flex flex-col gap-1.5">
                        <Label for="admin-create-password-confirm">Confirm Password</Label>
                        <Input
                            id="admin-create-password-confirm"
                            v-model="createUserForm.password_confirmation"
                            type="password"
                            required
                            autocomplete="new-password"
                        />
                    </div>
                </div>
                <p v-if="createUserForm.errors.password" class="text-xs text-destructive">
                    {{ createUserForm.errors.password }}
                </p>

                <DialogFooter>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="createUserForm.processing"
                        @click="handleCreateUserDialogChange(false)"
                    >
                        Cancel
                    </Button>
                    <Button type="submit" :disabled="createUserForm.processing">
                        <Loader2 v-if="createUserForm.processing" class="animate-spin" />
                        {{ createUserForm.processing ? 'Creating…' : 'Create Account' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <!-- Suspend User Dialog -->
    <Dialog :open="suspendingUser !== null" @update:open="handleSuspendDialogChange">
        <DialogContent class="sm:max-w-md">
            <DialogHeader>
                <DialogTitle>Suspend user account?</DialogTitle>
                <DialogDescription>
                    <strong class="text-foreground">{{ suspendingUser?.name }}</strong>
                    ({{ suspendingUser?.email }}) will be signed out of all devices and blocked from signing in until
                    restored.
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submitSuspendUser">
                <div class="flex flex-col gap-1.5">
                    <Label for="suspend-reason">
                        Reason <span class="font-normal text-muted-foreground">(optional, internal audit note)</span>
                    </Label>
                    <Input
                        id="suspend-reason"
                        v-model="suspendForm.reason"
                        type="text"
                        maxlength="255"
                        placeholder="e.g., Account temporarily disabled on request"
                        :aria-invalid="Boolean(suspendForm.errors.reason)"
                    />
                    <p v-if="suspendForm.errors.reason" class="text-xs text-destructive">
                        {{ suspendForm.errors.reason }}
                    </p>
                </div>

                <DialogFooter>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="suspendForm.processing"
                        @click="handleSuspendDialogChange(false)"
                    >
                        Cancel
                    </Button>
                    <Button type="submit" variant="destructive" :disabled="suspendForm.processing">
                        <Loader2 v-if="suspendForm.processing" class="animate-spin" />
                        {{ suspendForm.processing ? 'Suspending…' : 'Suspend Account' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <!-- One-Time Password Reset Link Dialog -->
    <Dialog :open="resetLinkResult !== null" @update:open="!$event && (resetLinkResult = null)">
        <DialogContent class="sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>One-Time Password Reset Link</DialogTitle>
                <DialogDescription>
                    Share this link securely with
                    <strong class="text-foreground">{{ resetLinkResult?.user_name }}</strong>
                    ({{ resetLinkResult?.user_email }}). For security, it cannot be viewed again after closing this
                    dialog.
                </DialogDescription>
            </DialogHeader>

            <div v-if="resetLinkResult" class="flex flex-col gap-3">
                <div class="flex items-center gap-2">
                    <Input :model-value="resetLinkResult.reset_url" readonly class="font-mono text-xs" />
                    <Button type="button" variant="outline" size="sm" @click="copyResetUrl">
                        <Check v-if="copiedResetLink" class="text-success" />
                        <Copy v-else />
                        {{ copiedResetLink ? 'Copied' : 'Copy' }}
                    </Button>
                </div>
                <p class="text-xs text-muted-foreground">
                    Single-use · Expires {{ formatDateTime(resetLinkResult.expires_at) }}
                </p>
            </div>

            <DialogFooter>
                <Button type="button" @click="resetLinkResult = null">Done</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
</template>
