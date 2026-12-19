<script setup lang="ts">
import { Heart, Skull, Swords, Trophy, Zap } from '@/components/icons';
import { computed, onBeforeUnmount, ref, watch } from 'vue';

import MonsterSprite from '@/components/quiz/MonsterSprite.vue';
import type { BattleMonster, BattleState } from '@/lib/quizBattle';
import { getActiveMonster } from '@/lib/quizBattle';

const props = defineProps<{
    state: BattleState;
}>();

const activeMonster = computed<BattleMonster | null>(() => {
    if (props.state.waves.length === 0) {
        return null;
    }
    return getActiveMonster(props.state) ?? props.state.waves[props.state.waves.length - 1] ?? null;
});

const hpPercent = computed(() => {
    const monster = activeMonster.value;
    if (!monster || monster.maxHp <= 0) {
        return 0;
    }
    return Math.max(0, Math.min(100, Math.round((monster.hp / monster.maxHp) * 100)));
});

const hpBarColorClass = computed(() => {
    if (hpPercent.value > 60) {
        return 'bg-success';
    }
    if (hpPercent.value > 30) {
        return 'bg-warning';
    }
    return 'bg-destructive';
});

const ghostHpPercent = ref(hpPercent.value);
const transientSpriteState = ref<'hurt' | 'attack' | null>(null);
const fxSeq = ref(0);
const damageFloat = ref<{ amount: number; crit: boolean } | null>(null);
const showSlash = ref<'hit' | 'crit' | null>(null);
const showDefeatBurst = ref(false);
const showHealFloat = ref(false);
const showPlayerHitFloat = ref(false);
const animatedHeartIndex = ref<{ index: number; kind: 'break' | 'heal' } | null>(null);
const announcement = ref('');
const streakPopKey = ref(0);

const timers = new Set<number>();

function schedule(fn: () => void, ms: number): void {
    if (typeof window === 'undefined') {
        return;
    }
    const id = window.setTimeout(() => {
        timers.delete(id);
        fn();
    }, ms);
    timers.add(id);
}

function clearTimers(): void {
    if (typeof window === 'undefined') {
        return;
    }
    for (const id of timers) {
        window.clearTimeout(id);
    }
    timers.clear();
}

onBeforeUnmount(clearTimers);

const lastMonsterKey = ref<string | undefined>(activeMonster.value?.instanceKey);

watch([() => activeMonster.value?.instanceKey, hpPercent], ([nextKey, nextHp], [, prevHp]) => {
    if (nextKey !== lastMonsterKey.value) {
        lastMonsterKey.value = nextKey;
        ghostHpPercent.value = nextHp;
        return;
    }
    if (prevHp === undefined || nextHp >= prevHp) {
        ghostHpPercent.value = nextHp;
        return;
    }
    schedule(() => {
        if (lastMonsterKey.value === nextKey) {
            ghostHpPercent.value = nextHp;
        }
    }, 60);
});

watch(
    () => props.state.lastActionSequence,
    (seq, prev) => {
        if (seq <= 0 || prev === undefined || seq === prev) {
            return;
        }
        const events = props.state.lastEvents;
        if (!events.length) {
            return;
        }

        fxSeq.value = seq;
        const parts: string[] = [];

        let nextSprite: 'hurt' | 'attack' | null = null;
        let nextDamage: { amount: number; crit: boolean } | null = null;
        let nextSlash: 'hit' | 'crit' | null = null;
        let defeatBurst = false;
        let healFloat = false;
        let playerHitFloat = false;
        let heartFx: { index: number; kind: 'break' | 'heal' } | null = null;

        for (const ev of events) {
            switch (ev.kind) {
                case 'hit':
                    nextSprite = 'hurt';
                    nextSlash = 'hit';
                    nextDamage = { amount: ev.damage ?? 0, crit: false };
                    parts.push(
                        `Hit ${ev.monsterName ?? activeMonster.value?.name ?? 'monster'} for ${ev.damage ?? 0} damage.`,
                    );
                    break;
                case 'crit':
                    nextSprite = 'hurt';
                    nextSlash = 'crit';
                    nextDamage = { amount: ev.damage ?? 0, crit: true };
                    streakPopKey.value = seq;
                    parts.push(
                        `Critical hit! ${ev.damage ?? 0} damage to ${ev.monsterName ?? activeMonster.value?.name ?? 'monster'}.`,
                    );
                    break;
                case 'monster_defeated':
                    nextSprite = 'hurt';
                    defeatBurst = true;
                    parts.push(`${ev.monsterName ?? 'Monster'} defeated!`);
                    break;
                case 'player_hit':
                    nextSprite = 'attack';
                    playerHitFloat = true;
                    heartFx = { index: props.state.lives, kind: 'break' };
                    parts.push(
                        `Ouch! Lost 1 life. ${props.state.lives} of ${props.state.maxLives} ${props.state.lives === 1 ? 'life' : 'lives'} remaining.`,
                    );
                    break;
                case 'heal':
                    healFloat = true;
                    heartFx = { index: Math.max(0, props.state.lives - 1), kind: 'heal' };
                    parts.push(`Recovered 1 life! ${props.state.lives} of ${props.state.maxLives} lives.`);
                    break;
                case 'victory':
                    defeatBurst = true;
                    parts.push('Victory! All waves defeated.');
                    break;
                case 'defeat':
                    parts.push('Defeat! Out of lives.');
                    break;
            }
        }

        if (props.state.streak >= 2) {
            streakPopKey.value = seq;
        }

        if (activeMonster.value && props.state.outcome === 'ongoing') {
            parts.push(`${activeMonster.value.name} HP: ${activeMonster.value.hp} of ${activeMonster.value.maxHp}.`);
        }

        announcement.value = parts.join(' ');
        transientSpriteState.value = nextSprite;
        showSlash.value = nextSlash;
        damageFloat.value = nextDamage;
        showDefeatBurst.value = defeatBurst;
        showHealFloat.value = healFloat;
        showPlayerHitFloat.value = playerHitFloat;
        animatedHeartIndex.value = heartFx;

        schedule(() => {
            if (fxSeq.value === seq) {
                transientSpriteState.value = null;
                showSlash.value = null;
                damageFloat.value = null;
                showDefeatBurst.value = false;
                showHealFloat.value = false;
                showPlayerHitFloat.value = false;
                animatedHeartIndex.value = null;
            }
        }, 1060);
    },
);

const spriteState = computed<'idle' | 'hurt' | 'attack' | 'enraged' | 'defeated'>(() => {
    const monster = activeMonster.value;
    if (!monster || monster.hp <= 0 || props.state.outcome === 'victory') {
        return 'defeated';
    }
    if (transientSpriteState.value) {
        return transientSpriteState.value;
    }
    if (hpPercent.value <= 30) {
        return 'enraged';
    }
    return 'idle';
});

const waveLabel = computed(() => {
    const monster = activeMonster.value;
    if (!monster) {
        return '';
    }
    const tierLabel = monster.tier === 'boss' ? 'Boss' : 'Minion';
    return `Wave ${monster.waveNumber} of ${props.state.waves.length} · ${tierLabel}`;
});

const isBoss = computed(() => activeMonster.value?.tier === 'boss');
const isCritStreak = computed(() => props.state.streak >= 3);
</script>

<template>
    <section
        v-if="state.waves.length > 0 && activeMonster"
        aria-label="Monster battle status"
        class="relative rounded-xl border bg-card shadow-sm transition-colors"
        :class="[
            state.outcome === 'victory'
                ? 'border-success-border/75'
                : state.outcome === 'defeat'
                  ? 'border-danger-border/75'
                  : isBoss
                    ? 'border-warning-border/75'
                    : 'border-border',
        ]"
    >
        <!-- Subtle top accent bar -->
        <div
            class="h-0.5 w-full rounded-t-[calc(var(--radius-xl)-1px)]"
            :class="[
                state.outcome === 'victory'
                    ? 'bg-success'
                    : state.outcome === 'defeat'
                      ? 'bg-destructive'
                      : isBoss
                        ? 'bg-warning'
                        : 'bg-primary/65',
            ]"
        />

        <!-- Compact Arena Bar -->
        <div
            class="flex flex-col gap-2 px-3 py-2 sm:min-h-[96px] sm:flex-row sm:items-center sm:justify-between sm:gap-4 sm:px-4 sm:py-2.5"
        >
            <!-- Player HUD -->
            <div
                class="flex min-w-0 items-center justify-between gap-2 sm:flex-col sm:items-start sm:justify-center sm:gap-1.5"
            >
                <div class="relative flex items-center gap-1">
                    <span
                        v-for="slot in state.maxLives"
                        :key="slot"
                        class="inline-flex items-center justify-center"
                        :class="[
                            animatedHeartIndex && animatedHeartIndex.index === slot - 1
                                ? animatedHeartIndex.kind === 'break'
                                    ? 'battle-heart-break'
                                    : 'battle-heart-heal'
                                : '',
                        ]"
                    >
                        <Heart
                            :size="18"
                            class="size-4 transition-colors duration-200 sm:size-[18px]"
                            :class="
                                slot <= state.lives
                                    ? 'fill-destructive text-destructive'
                                    : 'fill-transparent text-muted-foreground/35'
                            "
                        />
                    </span>

                    <!-- Heal / Player hit transient floats -->
                    <span
                        v-if="showHealFloat"
                        :key="`heal-${fxSeq}`"
                        aria-hidden="true"
                        class="battle-float-heal pointer-events-none absolute -top-2 left-full ml-1.5 font-mono text-xs font-bold whitespace-nowrap text-success"
                    >
                        +1 ♥
                    </span>
                    <span
                        v-else-if="showPlayerHitFloat"
                        :key="`phit-${fxSeq}`"
                        aria-hidden="true"
                        class="battle-float-player-hit pointer-events-none absolute -top-2 left-full ml-1.5 font-mono text-xs font-bold whitespace-nowrap text-destructive"
                    >
                        -1 ♥
                    </span>

                    <span class="sr-only">{{ state.lives }} of {{ state.maxLives }} lives remaining</span>
                </div>

                <!-- Wave + Streak row -->
                <div class="flex flex-wrap items-center gap-1.5">
                    <span
                        class="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 font-mono text-[10px] font-semibold tracking-tight whitespace-nowrap sm:text-[11px]"
                        :class="
                            isBoss
                                ? 'border border-warning-border/70 bg-warning-subtle text-warning'
                                : 'border border-border/80 bg-muted/70 text-muted-foreground'
                        "
                    >
                        <Skull v-if="isBoss" :size="11" class="size-2.5 sm:size-3" />
                        <Swords v-else :size="11" class="size-2.5 sm:size-3" />
                        {{ waveLabel }}
                    </span>

                    <span
                        v-if="state.streak >= 2"
                        :key="`streak-${streakPopKey}`"
                        class="battle-streak-pop inline-flex items-center gap-0.5 rounded-md border px-1.5 py-0.5 font-mono text-[10px] font-bold whitespace-nowrap sm:text-[11px]"
                        :class="
                            isCritStreak
                                ? 'border-warning-border bg-warning-subtle text-warning'
                                : 'border-accent-border bg-accent-tint text-primary'
                        "
                    >
                        <Zap :size="11" class="size-2.5 sm:size-3" />
                        {{ isCritStreak ? `${state.streak}x CRIT!` : `${state.streak}x` }}
                    </span>

                    <span
                        v-if="state.monstersDefeated > 0"
                        class="hidden items-center gap-0.5 font-mono text-[10px] font-medium text-muted-foreground tabular-nums md:inline-flex"
                        title="Monsters defeated"
                    >
                        <Trophy :size="11" class="size-3 text-brand-spark" />
                        {{ state.monstersDefeated }}
                    </span>
                </div>
            </div>

            <!-- Subtle divider on desktop -->
            <div class="hidden h-12 w-px shrink-0 bg-border/80 sm:block" aria-hidden="true" />

            <!-- Monster Stage -->
            <div class="flex min-w-0 flex-1 items-center gap-2.5 sm:gap-3.5">
                <!-- Monster Info & HP Bar -->
                <div class="flex min-w-0 flex-1 flex-col gap-1">
                    <div class="flex items-baseline justify-between gap-2">
                        <div class="flex min-w-0 items-center gap-1.5">
                            <span class="truncate text-xs font-semibold text-foreground sm:text-sm">
                                {{ activeMonster.name }}
                            </span>
                            <span
                                v-if="isBoss"
                                class="hidden shrink-0 rounded bg-danger-subtle px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase tracking-wider text-destructive sm:inline-flex"
                            >
                                Boss
                            </span>
                            <span class="hidden truncate text-xs text-muted-foreground lg:inline">
                                {{ activeMonster.title }}
                            </span>
                        </div>

                        <span
                            class="shrink-0 font-mono text-[11px] font-semibold text-foreground tabular-nums sm:text-xs"
                        >
                            {{ Math.max(0, activeMonster.hp) }}
                            <span class="font-normal text-muted-foreground">/ {{ activeMonster.maxHp }}</span>
                        </span>
                    </div>

                    <!-- RPG HP Bar with ghost trail -->
                    <div
                        class="relative h-2.5 w-full overflow-hidden rounded-full bg-muted ring-1 ring-border/70 ring-inset sm:h-3"
                        role="progressbar"
                        :aria-label="`${activeMonster.name} HP`"
                        :aria-valuenow="Math.max(0, activeMonster.hp)"
                        :aria-valuemin="0"
                        :aria-valuemax="activeMonster.maxHp"
                    >
                        <!-- Delayed ghost damage bar -->
                        <div
                            class="battle-hp-ghost absolute inset-y-0 left-0 rounded-full bg-brand-spark/55"
                            :style="{ width: `${ghostHpPercent}%` }"
                        />
                        <!-- Active HP bar -->
                        <div
                            class="relative h-full rounded-full transition-[width,background-color] duration-200 ease-out"
                            :class="hpBarColorClass"
                            :style="{ width: `${hpPercent}%` }"
                        >
                            <div class="absolute inset-x-0 top-0 h-[38%] rounded-full bg-card/30" aria-hidden="true" />
                        </div>
                    </div>
                </div>

                <!-- Sprite + Combat FX Stage -->
                <div class="relative flex shrink-0 items-center justify-center">
                    <!-- Defeat ring burst -->
                    <span
                        v-if="showDefeatBurst"
                        :key="`burst-${fxSeq}`"
                        aria-hidden="true"
                        class="battle-defeat-burst pointer-events-none absolute inset-0 rounded-full border-2 border-brand-spark/80 bg-brand-spark/15"
                    />

                    <!-- Monster sprite (compact on mobile, full on sm+) -->
                    <MonsterSprite
                        class="sm:hidden"
                        :monster-id="activeMonster.id"
                        :state="spriteState"
                        :tier="activeMonster.tier"
                        :accent="activeMonster.accent"
                        compact
                    />
                    <MonsterSprite
                        class="hidden sm:inline-flex"
                        :monster-id="activeMonster.id"
                        :state="spriteState"
                        :tier="activeMonster.tier"
                        :accent="activeMonster.accent"
                    />

                    <!-- Slash wipe FX -->
                    <span
                        v-if="showSlash"
                        :key="`slash-${fxSeq}`"
                        aria-hidden="true"
                        class="pointer-events-none absolute inset-x-0 top-1/2 -translate-y-1/2 rounded-full"
                        :class="
                            showSlash === 'crit'
                                ? 'battle-slash-fx-crit h-1.5 bg-brand-spark shadow-[0_0_12px_var(--brand-spark)]'
                                : 'battle-slash-fx h-1 bg-card shadow-[0_0_8px_var(--primary)]'
                        "
                    />

                    <!-- Floating damage text -->
                    <span
                        v-if="damageFloat"
                        :key="`dmg-${fxSeq}`"
                        aria-hidden="true"
                        class="pointer-events-none absolute top-0 left-1/2 z-10 font-mono font-extrabold whitespace-nowrap drop-shadow-sm"
                        :class="
                            damageFloat.crit
                                ? 'battle-float-damage-crit text-sm text-brand-spark sm:text-base'
                                : 'battle-float-damage text-xs text-destructive sm:text-sm'
                        "
                    >
                        {{ damageFloat.crit ? `-${damageFloat.amount} CRIT!` : `-${damageFloat.amount}` }}
                    </span>
                </div>
            </div>
        </div>

        <!-- Outcome Banner Strip -->
        <div
            v-if="state.outcome === 'victory' || state.outcome === 'defeat'"
            class="battle-banner-in flex flex-wrap items-center justify-between gap-2 rounded-b-[calc(var(--radius-xl)-1px)] border-t px-3 py-1.5 text-xs font-medium sm:px-4"
            :class="
                state.outcome === 'victory'
                    ? 'border-success-border/60 bg-success-subtle text-success'
                    : 'border-danger-border/60 bg-danger-subtle text-destructive'
            "
        >
            <span class="inline-flex items-center gap-1.5 font-semibold">
                <Trophy v-if="state.outcome === 'victory'" :size="14" class="size-3.5" />
                <Skull v-else :size="14" class="size-3.5" />
                {{ state.outcome === 'victory' ? 'Victory! All monsters defeated' : 'Defeated · Out of lives' }}
            </span>
            <span class="font-mono text-[11px] tabular-nums opacity-90">
                {{ state.totalDamageDealt }} dmg · {{ state.criticalHits }} crits · {{ state.bestStreak }}x best
            </span>
        </div>

        <!-- Screen reader live combat announcer -->
        <p class="sr-only" aria-live="polite" aria-atomic="true">
            {{ announcement }}
        </p>
    </section>
</template>
