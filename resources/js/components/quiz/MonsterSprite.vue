<script setup lang="ts">
import { computed } from 'vue';

import type { MonsterAccent, MonsterSpriteId, MonsterTier } from '@/lib/quizBattle';

const props = withDefaults(
    defineProps<{
        monsterId: MonsterSpriteId;
        state: 'idle' | 'hurt' | 'attack' | 'enraged' | 'defeated';
        tier: MonsterTier;
        accent?: MonsterAccent;
        compact?: boolean;
    }>(),
    {
        accent: 'primary',
        compact: false,
    },
);

const accentCssVar = computed(() => {
    switch (props.accent) {
        case 'spark':
            return 'var(--brand-spark)';
        case 'warning':
            return 'var(--warning)';
        case 'destructive':
            return 'var(--destructive)';
        case 'success':
            return 'var(--success)';
        case 'primary':
        default:
            return 'var(--primary)';
    }
});

const spriteStyle = computed(() => ({
    '--monster-accent': accentCssVar.value,
    '--monster-body': 'color-mix(in oklch, var(--monster-accent) 78%, var(--card) 22%)',
    '--monster-shade': 'color-mix(in oklch, var(--monster-accent) 56%, var(--foreground) 44%)',
    '--monster-tint': 'color-mix(in oklch, var(--monster-accent) 24%, var(--card) 76%)',
    '--monster-aura': 'color-mix(in oklch, var(--monster-accent) 26%, transparent)',
    '--monster-eye':
        props.state === 'enraged' ? 'var(--warning)' : props.state === 'attack' ? 'var(--destructive)' : 'var(--card)',
    '--monster-stroke': 'color-mix(in oklch, var(--foreground) 72%, var(--monster-accent) 28%)',
}));

const motionClass = computed(() => {
    switch (props.state) {
        case 'hurt':
            return 'battle-monster-hurt';
        case 'attack':
            return 'battle-monster-attack';
        case 'enraged':
            return 'battle-monster-enraged';
        case 'defeated':
            return 'battle-monster-defeated';
        case 'idle':
        default:
            return props.tier === 'boss' ? 'battle-monster-idle-boss' : 'battle-monster-idle';
    }
});

const isBoss = computed(() => props.tier === 'boss');
</script>

<template>
    <div
        class="relative inline-flex shrink-0 items-center justify-center select-none"
        :class="compact ? 'size-12' : 'size-16 sm:size-[4.5rem]'"
        :style="spriteStyle"
        aria-hidden="true"
    >
        <!-- Ambient floor shadow & boss/enraged aura -->
        <svg viewBox="0 0 80 80" class="pointer-events-none absolute inset-0 size-full overflow-visible">
            <ellipse
                cx="40"
                cy="70"
                :rx="isBoss ? 27 : 21"
                :ry="isBoss ? 5.5 : 4.5"
                fill="color-mix(in oklch, var(--foreground) 14%, transparent)"
            />
            <circle
                v-if="isBoss && state !== 'defeated'"
                cx="40"
                cy="41"
                r="30"
                fill="var(--monster-aura)"
                :opacity="state === 'enraged' ? 0.9 : 0.45"
            />
            <circle
                v-if="state === 'enraged'"
                cx="40"
                cy="41"
                r="33"
                fill="none"
                stroke="var(--destructive)"
                stroke-width="1.6"
                stroke-dasharray="5 5"
                opacity="0.7"
            />
        </svg>

        <!-- Monster SVG -->
        <svg viewBox="0 0 80 80" class="relative size-full overflow-visible" :class="motionClass">
            <!-- 1. Syntax Slime -->
            <g v-if="monsterId === 'syntax_slime'">
                <!-- Orbiting syntax glyphs -->
                <path
                    d="M15 28 l-3.5 3.5 l3.5 3.5"
                    fill="none"
                    stroke="var(--monster-accent)"
                    stroke-width="2.2"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    opacity="0.75"
                />
                <path
                    d="M65 26 l3.5 3.5 l-3.5 3.5"
                    fill="none"
                    stroke="var(--monster-accent)"
                    stroke-width="2.2"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    opacity="0.75"
                />
                <circle
                    cx="22"
                    cy="18"
                    r="2.6"
                    fill="var(--monster-tint)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.6"
                />
                <circle
                    cx="59"
                    cy="16"
                    r="1.9"
                    fill="var(--monster-tint)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.4"
                />
                <!-- Jelly dome body -->
                <path
                    d="M15 58 C14 34, 24 20, 40 20 C56 20, 66 34, 65 58 C65 65, 58 68, 49 66.5 C45 69, 35 69, 31 66.5 C22 68, 15 65, 15 58 Z"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                    stroke-linejoin="round"
                />
                <!-- Inner jelly sheen -->
                <path
                    d="M22 50 C22 36, 29 27, 40 27 C46 27, 50 29, 53 33 C45 31, 31 35, 25 49 Z"
                    fill="var(--monster-tint)"
                    opacity="0.72"
                />
                <ellipse
                    cx="29"
                    cy="31"
                    rx="4.5"
                    ry="2.2"
                    transform="rotate(-24 29 31)"
                    fill="oklch(0.99 0 0 / 0.72)"
                />
                <!-- Base wobble shade -->
                <path
                    d="M18 59 C24 64, 56 64, 62 59 C61 64, 55 67, 49 65.5 C45 68, 35 68, 31 65.5 C25 67, 19 64, 18 59 Z"
                    fill="var(--monster-shade)"
                    opacity="0.45"
                />
                <!-- Face -->
                <g v-if="state === 'hurt'">
                    <path
                        d="M26 42 L33 46 L26 50"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.6"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                    <path
                        d="M54 42 L47 46 L54 50"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.6"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                    <ellipse cx="40" cy="54" rx="4.5" ry="3.2" fill="var(--monster-stroke)" />
                </g>
                <g v-else-if="state === 'defeated'">
                    <path
                        d="M26 43 L33 50 M33 43 L26 50"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.4"
                        stroke-linecap="round"
                    />
                    <path
                        d="M47 43 L54 50 M54 43 L47 50"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.4"
                        stroke-linecap="round"
                    />
                    <path
                        d="M34 55 Q37 52 40 55 Q43 58 46 55"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.2"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else-if="state === 'attack' || state === 'enraged'">
                    <path d="M25 41 L34 45" stroke="var(--monster-stroke)" stroke-width="2.6" stroke-linecap="round" />
                    <path d="M55 41 L46 45" stroke="var(--monster-stroke)" stroke-width="2.6" stroke-linecap="round" />
                    <circle cx="31" cy="48" r="4" fill="var(--monster-stroke)" />
                    <circle cx="49" cy="48" r="4" fill="var(--monster-stroke)" />
                    <circle cx="31.5" cy="47.5" r="1.6" fill="var(--monster-eye)" />
                    <circle cx="49.5" cy="47.5" r="1.6" fill="var(--monster-eye)" />
                    <path
                        d="M33 57 L36 53 L40 57 L44 53 L47 57"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.2"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                </g>
                <g v-else>
                    <circle cx="31" cy="46" r="4.2" fill="var(--monster-stroke)" />
                    <circle cx="49" cy="46" r="4.2" fill="var(--monster-stroke)" />
                    <circle cx="32.4" cy="44.6" r="1.5" fill="oklch(0.99 0 0 / 0.9)" />
                    <circle cx="50.4" cy="44.6" r="1.5" fill="oklch(0.99 0 0 / 0.9)" />
                    <path
                        d="M35 53 Q40 58 45 53"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.3"
                        stroke-linecap="round"
                    />
                </g>
            </g>

            <!-- 2. Procrastination Golem -->
            <g v-else-if="monsterId === 'procrastination_golem'">
                <!-- Left & right boulder arms -->
                <rect
                    x="11"
                    y="34"
                    width="13"
                    height="26"
                    rx="4"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.3"
                />
                <rect
                    x="56"
                    y="34"
                    width="13"
                    height="26"
                    rx="4"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.3"
                />
                <!-- Knuckle plates -->
                <line
                    x1="13"
                    y1="53"
                    x2="22"
                    y2="53"
                    stroke="var(--monster-tint)"
                    stroke-width="2"
                    stroke-linecap="round"
                    opacity="0.6"
                />
                <line
                    x1="58"
                    y1="53"
                    x2="67"
                    y2="53"
                    stroke="var(--monster-tint)"
                    stroke-width="2"
                    stroke-linecap="round"
                    opacity="0.6"
                />
                <!-- Heavy stone legs -->
                <rect
                    x="26"
                    y="59"
                    width="11"
                    height="10"
                    rx="2.5"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.2"
                />
                <rect
                    x="43"
                    y="59"
                    width="11"
                    height="10"
                    rx="2.5"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.2"
                />
                <!-- Torso slab -->
                <path
                    d="M21 31 L26 24 L54 24 L59 31 L56 61 L24 61 Z"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                    stroke-linejoin="round"
                />
                <!-- Chest bevel -->
                <path d="M26 29 L54 29 L52 44 L28 44 Z" fill="var(--monster-tint)" opacity="0.32" />
                <!-- Clock rune core -->
                <circle cx="40" cy="50" r="6.8" fill="var(--card)" stroke="var(--monster-stroke)" stroke-width="2" />
                <path
                    d="M40 46.5 V50 L43 52"
                    fill="none"
                    stroke="var(--monster-accent)"
                    stroke-width="2"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                />
                <!-- Head slab -->
                <rect
                    x="28"
                    y="13"
                    width="24"
                    height="16"
                    rx="4"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                />
                <!-- Tiny moss/snooze notch -->
                <path
                    d="M35 13 L39 9 L45 13"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.8"
                    stroke-linejoin="round"
                />
                <!-- Eyes on visor -->
                <rect x="31" y="18" width="18" height="7" rx="2.5" fill="var(--monster-stroke)" />
                <g v-if="state === 'hurt'">
                    <path
                        d="M34 20 L38 21.5 L34 23"
                        fill="none"
                        stroke="var(--monster-eye)"
                        stroke-width="1.8"
                        stroke-linecap="round"
                    />
                    <path
                        d="M46 20 L42 21.5 L46 23"
                        fill="none"
                        stroke="var(--monster-eye)"
                        stroke-width="1.8"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else-if="state === 'defeated'">
                    <path
                        d="M34 19.5 L38 23.5 M38 19.5 L34 23.5"
                        stroke="var(--muted-foreground)"
                        stroke-width="1.7"
                        stroke-linecap="round"
                    />
                    <path
                        d="M42 19.5 L46 23.5 M46 19.5 L42 23.5"
                        stroke="var(--muted-foreground)"
                        stroke-width="1.7"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else-if="state === 'attack' || state === 'enraged'">
                    <path d="M33 20 L38.5 22 L33 23.2 Z" fill="var(--monster-eye)" />
                    <path d="M47 20 L41.5 22 L47 23.2 Z" fill="var(--monster-eye)" />
                </g>
                <g v-else>
                    <rect x="34" y="20" width="4" height="3" rx="1" fill="var(--monster-eye)" />
                    <rect x="42" y="20" width="4" height="3" rx="1" fill="var(--monster-eye)" />
                </g>
            </g>

            <!-- 3. Amnesia Wraith -->
            <g v-else-if="monsterId === 'amnesia_wraith'">
                <!-- Floating forgotten-page wisps -->
                <rect
                    x="13"
                    y="24"
                    width="9"
                    height="12"
                    rx="1.5"
                    transform="rotate(-18 17 30)"
                    fill="var(--monster-tint)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.6"
                />
                <line
                    x1="15.5"
                    y1="28"
                    x2="19.5"
                    y2="27"
                    stroke="var(--monster-accent)"
                    stroke-width="1.4"
                    stroke-linecap="round"
                />
                <line
                    x1="16"
                    y1="31.5"
                    x2="19.5"
                    y2="30.5"
                    stroke="var(--monster-accent)"
                    stroke-width="1.4"
                    stroke-linecap="round"
                    opacity="0.7"
                />
                <rect
                    x="59"
                    y="20"
                    width="8"
                    height="11"
                    rx="1.5"
                    transform="rotate(16 63 25)"
                    fill="var(--monster-tint)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.6"
                />
                <line
                    x1="61"
                    y1="24"
                    x2="65"
                    y2="25"
                    stroke="var(--monster-accent)"
                    stroke-width="1.4"
                    stroke-linecap="round"
                />
                <!-- Cloak body -->
                <path
                    d="M40 12 C26 12, 20 26, 20 42 L17 62 L26 57 L33 65 L40 58 L47 65 L54 57 L63 62 L60 42 C60 26, 54 12, 40 12 Z"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                    stroke-linejoin="round"
                />
                <!-- Mantle drape -->
                <path
                    d="M23 36 C28 43, 52 43, 57 36"
                    fill="none"
                    stroke="var(--monster-tint)"
                    stroke-width="2.5"
                    opacity="0.7"
                />
                <!-- Shadowy hood interior -->
                <ellipse cx="40" cy="31" rx="12" ry="11.5" fill="var(--monster-stroke)" />
                <!-- Hood peak fold -->
                <path
                    d="M31 20 Q40 13 49 20"
                    fill="none"
                    stroke="var(--monster-tint)"
                    stroke-width="2"
                    stroke-linecap="round"
                    opacity="0.55"
                />
                <!-- Eyes inside hood -->
                <g v-if="state === 'hurt'">
                    <path
                        d="M32 28 L37 31 L32 34"
                        fill="none"
                        stroke="var(--monster-eye)"
                        stroke-width="2.2"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                    <path
                        d="M48 28 L43 31 L48 34"
                        fill="none"
                        stroke="var(--monster-eye)"
                        stroke-width="2.2"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                </g>
                <g v-else-if="state === 'defeated'">
                    <path
                        d="M32 28 L37 33 M37 28 L32 33"
                        stroke="var(--muted-foreground)"
                        stroke-width="2"
                        stroke-linecap="round"
                    />
                    <path
                        d="M43 28 L48 33 M48 28 L43 33"
                        stroke="var(--muted-foreground)"
                        stroke-width="2"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else-if="state === 'attack' || state === 'enraged'">
                    <path d="M31 28 L38 31.5 L32 33 Z" fill="var(--monster-eye)" />
                    <path d="M49 28 L42 31.5 L48 33 Z" fill="var(--monster-eye)" />
                    <path
                        d="M35 37 Q40 34 45 37"
                        fill="none"
                        stroke="var(--monster-eye)"
                        stroke-width="1.8"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else>
                    <ellipse cx="35" cy="31" rx="2.6" ry="3.2" fill="var(--monster-eye)" />
                    <ellipse cx="45" cy="31" rx="2.6" ry="3.2" fill="var(--monster-eye)" />
                </g>
            </g>

            <!-- 4. Brain Fog Mimic -->
            <g v-else-if="monsterId === 'brain_fog_mimic'">
                <!-- Swirling fog wisps behind -->
                <circle cx="23" cy="24" r="9" fill="var(--monster-tint)" opacity="0.7" />
                <circle cx="57" cy="22" r="8" fill="var(--monster-tint)" opacity="0.65" />
                <circle cx="40" cy="18" r="10" fill="var(--monster-tint)" opacity="0.78" />
                <!-- Chest/tome lower box -->
                <rect
                    x="16"
                    y="42"
                    width="48"
                    height="22"
                    rx="5"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                />
                <!-- Wood/binding straps -->
                <rect x="24" y="42" width="5.5" height="22" fill="var(--monster-shade)" opacity="0.55" />
                <rect x="50.5" y="42" width="5.5" height="22" fill="var(--monster-shade)" opacity="0.55" />
                <!-- Open mouth interior -->
                <path d="M18 42 Q40 33 62 42 Z" fill="var(--monster-stroke)" />
                <!-- Hinged upper lid -->
                <path
                    d="M14 39 L20 24 C23 19, 57 19, 60 24 L66 39 Z"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                    stroke-linejoin="round"
                />
                <!-- Lid shine & clasp -->
                <path
                    d="M24 26 L56 26"
                    stroke="var(--monster-tint)"
                    stroke-width="2"
                    stroke-linecap="round"
                    opacity="0.55"
                />
                <!-- Jagged teeth -->
                <path
                    d="M21 41 L25 46 L29 41 L33 46 L37 41 L43 46 L47 41 L51 46 L55 41 L59 45"
                    fill="var(--card)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.8"
                    stroke-linejoin="round"
                />
                <!-- Bookmark tongue -->
                <path
                    v-if="state !== 'hurt'"
                    d="M37 47 L43 47 L44 56 L40 53 L36 56 Z"
                    fill="var(--destructive)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.6"
                    stroke-linejoin="round"
                />
                <!-- Peeking eyes inside lid -->
                <g v-if="state === 'hurt'">
                    <path
                        d="M29 31 L34 34 L29 37"
                        fill="none"
                        stroke="var(--monster-eye)"
                        stroke-width="2.1"
                        stroke-linecap="round"
                    />
                    <path
                        d="M51 31 L46 34 L51 37"
                        fill="none"
                        stroke="var(--monster-eye)"
                        stroke-width="2.1"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else-if="state === 'defeated'">
                    <path
                        d="M29 31 L34 36 M34 31 L29 36"
                        stroke="var(--monster-eye)"
                        stroke-width="2"
                        stroke-linecap="round"
                    />
                    <path
                        d="M46 31 L51 36 M51 31 L46 36"
                        stroke="var(--monster-eye)"
                        stroke-width="2"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else-if="state === 'attack' || state === 'enraged'">
                    <path d="M28 31 L36 35 L29 36.5 Z" fill="var(--monster-eye)" />
                    <path d="M52 31 L44 35 L51 36.5 Z" fill="var(--monster-eye)" />
                </g>
                <g v-else>
                    <circle
                        cx="32"
                        cy="34"
                        r="3.4"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.5"
                    />
                    <circle
                        cx="48"
                        cy="34"
                        r="3.4"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.5"
                    />
                    <circle cx="32.5" cy="34" r="1.4" fill="var(--monster-stroke)" />
                    <circle cx="47.5" cy="34" r="1.4" fill="var(--monster-stroke)" />
                </g>
            </g>

            <!-- 5. Exam Hydra (Boss) -->
            <g v-else-if="monsterId === 'exam_hydra'">
                <!-- Left neck & head -->
                <path
                    d="M32 58 C20 55, 16 44, 19 32 C14 31, 12 27, 16 23 L25 22 C28 24, 28 30, 25 33 C24 41, 28 48, 35 50"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.2"
                    stroke-linejoin="round"
                />
                <circle cx="20" cy="27" r="1.9" fill="var(--monster-eye)" />
                <!-- Right neck & head -->
                <path
                    d="M48 58 C60 55, 64 44, 61 32 C66 31, 68 27, 64 23 L55 22 C52 24, 52 30, 55 33 C56 41, 52 48, 45 50"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.2"
                    stroke-linejoin="round"
                />
                <circle cx="60" cy="27" r="1.9" fill="var(--monster-eye)" />
                <!-- Armored base torso -->
                <path
                    d="M24 64 C24 52, 31 46, 40 46 C49 46, 56 52, 56 64 Z"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                    stroke-linejoin="round"
                />
                <!-- Chest scale chevrons -->
                <path
                    d="M32 57 L40 52 L48 57 M34 63 L40 59 L46 63"
                    fill="none"
                    stroke="var(--monster-tint)"
                    stroke-width="2"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    opacity="0.7"
                />
                <!-- Center neck -->
                <rect
                    x="33"
                    y="34"
                    width="14"
                    height="16"
                    rx="4"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.2"
                />
                <!-- Boss crown horns -->
                <path
                    d="M31 20 L29 10 L36 16 L40 8 L44 16 L51 10 L49 20 Z"
                    fill="var(--brand-spark)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.9"
                    stroke-linejoin="round"
                />
                <!-- Center dragon head -->
                <path
                    d="M27 25 C27 17, 53 17, 53 25 L50 38 C46 41, 34 41, 30 38 Z"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                    stroke-linejoin="round"
                />
                <!-- Center face -->
                <g v-if="state === 'hurt'">
                    <path
                        d="M32 25 L37 28 L32 31"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.2"
                        stroke-linecap="round"
                    />
                    <path
                        d="M48 25 L43 28 L48 31"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.2"
                        stroke-linecap="round"
                    />
                    <line
                        x1="36"
                        y1="35"
                        x2="44"
                        y2="35"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.2"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else-if="state === 'defeated'">
                    <path
                        d="M32 25 L37 30 M37 25 L32 30"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.1"
                        stroke-linecap="round"
                    />
                    <path
                        d="M43 25 L48 30 M48 25 L43 30"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.1"
                        stroke-linecap="round"
                    />
                    <path
                        d="M35 35 Q40 32 45 35"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else-if="state === 'attack' || state === 'enraged'">
                    <path
                        d="M31 24 L38 28 L32 29.5 Z"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.2"
                    />
                    <path
                        d="M49 24 L42 28 L48 29.5 Z"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.2"
                    />
                    <path
                        d="M33 35 L36 32 L40 36 L44 32 L47 35"
                        fill="var(--card)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.7"
                        stroke-linejoin="round"
                    />
                </g>
                <g v-else>
                    <ellipse
                        cx="34.5"
                        cy="27.5"
                        rx="3"
                        ry="2.4"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.5"
                    />
                    <ellipse
                        cx="45.5"
                        cy="27.5"
                        rx="3"
                        ry="2.4"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.5"
                    />
                    <path
                        d="M35 34 L38 36 L40 34 L42 36 L45 34"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.8"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                </g>
            </g>

            <!-- 6. Deadline Drake (Boss) -->
            <g v-else>
                <!-- Swept bat/dragon wings -->
                <path
                    d="M27 38 L10 22 L14 36 L8 42 L18 45 L15 54 L28 49 Z"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.2"
                    stroke-linejoin="round"
                />
                <path
                    d="M53 38 L70 22 L66 36 L72 42 L62 45 L65 54 L52 49 Z"
                    fill="var(--monster-shade)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.2"
                    stroke-linejoin="round"
                />
                <!-- Curled tail -->
                <path
                    d="M49 60 C60 62, 65 58, 63 53 C61 50, 56 52, 57 56"
                    fill="none"
                    stroke="var(--monster-stroke)"
                    stroke-width="4.5"
                    stroke-linecap="round"
                />
                <path
                    d="M49 60 C60 62, 65 58, 63 53 C61 50, 56 52, 57 56"
                    fill="none"
                    stroke="var(--monster-body)"
                    stroke-width="2.2"
                    stroke-linecap="round"
                />
                <!-- Swept dragon horns -->
                <path
                    d="M32 22 L24 10 L35 17 Z"
                    fill="var(--brand-spark)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.9"
                    stroke-linejoin="round"
                />
                <path
                    d="M48 22 L56 10 L45 17 Z"
                    fill="var(--brand-spark)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.9"
                    stroke-linejoin="round"
                />
                <!-- Body -->
                <path
                    d="M28 40 C26 52, 29 64, 40 64 C51 64, 54 52, 52 40 Z"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                    stroke-linejoin="round"
                />
                <!-- Armored belly with hourglass emblem -->
                <ellipse
                    cx="40"
                    cy="52"
                    rx="8.5"
                    ry="9.5"
                    fill="var(--monster-tint)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.6"
                />
                <path
                    d="M36.5 47.5 H43.5 L40 52 L43.5 56.5 H36.5 L40 52 Z"
                    fill="var(--brand-spark)"
                    stroke="var(--monster-stroke)"
                    stroke-width="1.3"
                    stroke-linejoin="round"
                />
                <!-- Head -->
                <path
                    d="M27 25 C27 16, 53 16, 53 25 L50 38 C46 42, 34 42, 30 38 Z"
                    fill="var(--monster-body)"
                    stroke="var(--monster-stroke)"
                    stroke-width="2.4"
                    stroke-linejoin="round"
                />
                <!-- Face -->
                <g v-if="state === 'hurt'">
                    <path
                        d="M32 25 L37 28 L32 31"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.3"
                        stroke-linecap="round"
                    />
                    <path
                        d="M48 25 L43 28 L48 31"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.3"
                        stroke-linecap="round"
                    />
                    <ellipse cx="40" cy="35.5" rx="3.8" ry="2.6" fill="var(--monster-stroke)" />
                </g>
                <g v-else-if="state === 'defeated'">
                    <path
                        d="M32 25 L37 30 M37 25 L32 30"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.1"
                        stroke-linecap="round"
                    />
                    <path
                        d="M43 25 L48 30 M48 25 L43 30"
                        stroke="var(--monster-stroke)"
                        stroke-width="2.1"
                        stroke-linecap="round"
                    />
                    <path
                        d="M35 35 Q40 32.5 45 35"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="2"
                        stroke-linecap="round"
                    />
                </g>
                <g v-else-if="state === 'attack' || state === 'enraged'">
                    <path
                        d="M31 24 L38 28 L31.5 29.5 Z"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.2"
                    />
                    <path
                        d="M49 24 L42 28 L48.5 29.5 Z"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.2"
                    />
                    <path
                        d="M34 36 L37 33 L40 36 L43 33 L46 36"
                        fill="var(--warning)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.5"
                        stroke-linejoin="round"
                    />
                </g>
                <g v-else>
                    <ellipse
                        cx="34.5"
                        cy="27.5"
                        rx="3.2"
                        ry="2.7"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.5"
                    />
                    <ellipse
                        cx="45.5"
                        cy="27.5"
                        rx="3.2"
                        ry="2.7"
                        fill="var(--monster-eye)"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.5"
                    />
                    <circle cx="34.5" cy="27.5" r="1.1" fill="var(--monster-stroke)" />
                    <circle cx="45.5" cy="27.5" r="1.1" fill="var(--monster-stroke)" />
                    <path
                        d="M35.5 34.5 L38 36.5 L42 36.5 L44.5 34.5"
                        fill="none"
                        stroke="var(--monster-stroke)"
                        stroke-width="1.8"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                </g>
            </g>

            <!-- Impact sparks during hurt -->
            <g v-if="state === 'hurt'" stroke="var(--brand-spark)" stroke-width="2.4" stroke-linecap="round">
                <line x1="12" y1="18" x2="18" y2="23" />
                <line x1="18" y1="12" x2="21" y2="19" />
                <line x1="68" y1="20" x2="62" y2="24" />
            </g>

            <!-- KO stars during defeated -->
            <g v-if="state === 'defeated'" fill="var(--warning)">
                <circle cx="24" cy="14" r="2.1" />
                <circle cx="56" cy="16" r="1.8" />
                <circle cx="40" cy="8" r="1.5" opacity="0.8" />
            </g>
        </svg>
    </div>
</template>
