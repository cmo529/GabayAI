import type { QuizSoundCue } from '@/lib/quizAudio';

export type BattleStartingLives = 1 | 3 | 5;
export type MonsterTier = 'minion' | 'boss';
export type MonsterAccent = 'primary' | 'spark' | 'warning' | 'destructive' | 'success';
export type MonsterSpriteId =
    | 'syntax_slime'
    | 'procrastination_golem'
    | 'amnesia_wraith'
    | 'brain_fog_mimic'
    | 'exam_hydra'
    | 'deadline_drake';

export interface BattleLivesOption {
    value: BattleStartingLives;
    label: string;
    shortLabel: string;
    description: string;
}

export const BATTLE_LIVES_OPTIONS: readonly BattleLivesOption[] = [
    {
        value: 3,
        label: '3 Hearts · Standard',
        shortLabel: '3 Hearts',
        description: 'Balanced challenge with room for two slips.',
    },
    {
        value: 5,
        label: '5 Hearts · Relaxed',
        shortLabel: '5 Hearts',
        description: 'Forgiving run ideal for learning a new deck.',
    },
    {
        value: 1,
        label: '1 Heart · Sudden Death',
        shortLabel: '1 Heart',
        description: 'One wrong answer ends the battle immediately.',
    },
] as const;

export const BATTLE_BASE_DAMAGE = 20;
export const BATTLE_CRIT_DAMAGE = 30;
export const BATTLE_CRIT_STREAK_THRESHOLD = 3;
export const BATTLE_HEAL_STREAK_INTERVAL = 5;

export interface MonsterDefinition {
    id: MonsterSpriteId;
    name: string;
    title: string;
    accent: MonsterAccent;
    preferredTier: MonsterTier;
}

export const MONSTER_ROSTER: readonly MonsterDefinition[] = [
    {
        id: 'syntax_slime',
        name: 'Syntax Slime',
        title: 'Swarming Slip-Up',
        accent: 'success',
        preferredTier: 'minion',
    },
    {
        id: 'procrastination_golem',
        name: 'Procrastination Golem',
        title: 'Keeper of Tomorrow',
        accent: 'warning',
        preferredTier: 'minion',
    },
    {
        id: 'amnesia_wraith',
        name: 'Amnesia Wraith',
        title: 'Shade of Recall',
        accent: 'primary',
        preferredTier: 'minion',
    },
    {
        id: 'brain_fog_mimic',
        name: 'Brain-Fog Mimic',
        title: 'Trickster of Doubt',
        accent: 'spark',
        preferredTier: 'minion',
    },
    {
        id: 'exam_hydra',
        name: 'Exam Hydra',
        title: 'Many-Headed Midterm',
        accent: 'warning',
        preferredTier: 'boss',
    },
    {
        id: 'deadline_drake',
        name: 'Deadline Drake',
        title: 'Wyrm of the Final Hour',
        accent: 'destructive',
        preferredTier: 'boss',
    },
] as const;

export interface BattleMonster {
    id: MonsterSpriteId;
    instanceKey: string;
    name: string;
    title: string;
    accent: MonsterAccent;
    tier: MonsterTier;
    waveNumber: number;
    maxHp: number;
    hp: number;
}

export type BattleOutcome = 'ongoing' | 'victory' | 'defeat';
export type BattleRank = 'S' | 'A' | 'B' | 'C';

export interface BattleAnswerEvent {
    questionId: number;
    isCorrect: boolean;
}

export type CombatEventKind = 'hit' | 'crit' | 'player_hit' | 'heal' | 'monster_defeated' | 'victory' | 'defeat';

export interface CombatEvent {
    kind: CombatEventKind;
    questionId: number;
    damage?: number;
    monsterName?: string;
    streak?: number;
    livesAfter?: number;
}

export interface BattleState {
    maxLives: BattleStartingLives;
    lives: number;
    streak: number;
    bestStreak: number;
    totalDamageDealt: number;
    criticalHits: number;
    monstersDefeated: number;
    waves: BattleMonster[];
    currentWaveIndex: number;
    outcome: BattleOutcome;
    answeredQuestionIds: number[];
    lastEvents: CombatEvent[];
    lastActionSequence: number;
}

const MINION_ROSTER = MONSTER_ROSTER.filter((monster) => monster.preferredTier === 'minion');
const BOSS_ROSTER = MONSTER_ROSTER.filter((monster) => monster.preferredTier === 'boss');

function normalizeSeed(deckId: number): number {
    if (!Number.isFinite(deckId)) {
        return 0;
    }
    return Math.abs(Math.trunc(deckId));
}

function buildMonsterInstance(
    definition: MonsterDefinition,
    deckId: number,
    waveNumber: number,
    tier: MonsterTier,
    maxHp: number,
): BattleMonster {
    return {
        id: definition.id,
        instanceKey: `${deckId}-w${waveNumber}-${definition.id}`,
        name: definition.name,
        title: definition.title,
        accent: definition.accent,
        tier,
        waveNumber,
        maxHp,
        hp: maxHp,
    };
}

function pickMonsterWithoutAdjacentDuplicate(
    pool: readonly MonsterDefinition[],
    index: number,
    previousId: MonsterSpriteId | null,
): MonsterDefinition {
    const candidate = pool[index % pool.length];
    if (pool.length <= 1 || candidate.id !== previousId) {
        return candidate;
    }
    return pool[(index + 1) % pool.length];
}

export function generateMonsterWave(questionCount: number, deckId: number): BattleMonster[] {
    const normalizedCount = Math.trunc(questionCount);
    if (!Number.isFinite(normalizedCount) || normalizedCount <= 0) {
        return [];
    }

    const seed = normalizeSeed(deckId);

    if (normalizedCount <= 5) {
        const bossDef = BOSS_ROSTER[seed % BOSS_ROSTER.length];
        const maxHp = normalizedCount * BATTLE_BASE_DAMAGE;
        return [buildMonsterInstance(bossDef, seed, 1, 'boss', maxHp)];
    }

    const totalWaveHp = Math.max(1, Math.ceil(normalizedCount * 0.85)) * BATTLE_BASE_DAMAGE;
    const minionCount = Math.max(1, Math.min(4, Math.floor((normalizedCount - 2) / 3)));
    const rawBossHp = Math.max(40, Math.round((totalWaveHp * 0.4) / 10) * 10);
    const bossHp = Math.min(rawBossHp, totalWaveHp - minionCount * 20);
    const remainingHp = totalWaveHp - bossHp;

    const remainingUnits = Math.round(remainingHp / 10);
    const baseUnits = Math.floor(remainingUnits / minionCount);
    const remainderUnits = remainingUnits % minionCount;

    const waves: BattleMonster[] = [];
    let previousId: MonsterSpriteId | null = null;

    for (let i = 0; i < minionCount; i += 1) {
        const waveNumber = i + 1;
        const extraUnit = i >= minionCount - remainderUnits ? 1 : 0;
        const minionHp = (baseUnits + extraUnit) * 10;
        const def = pickMonsterWithoutAdjacentDuplicate(MINION_ROSTER, seed + i, previousId);
        waves.push(buildMonsterInstance(def, seed, waveNumber, 'minion', minionHp));
        previousId = def.id;
    }

    const bossDef = pickMonsterWithoutAdjacentDuplicate(BOSS_ROSTER, seed + minionCount, previousId);
    waves.push(buildMonsterInstance(bossDef, seed, minionCount + 1, 'boss', bossHp));

    return waves;
}

export function createBattleState(options: {
    questionCount: number;
    deckId: number;
    maxLives: BattleStartingLives;
}): BattleState {
    const waves = generateMonsterWave(options.questionCount, options.deckId);

    return {
        maxLives: options.maxLives,
        lives: options.maxLives,
        streak: 0,
        bestStreak: 0,
        totalDamageDealt: 0,
        criticalHits: 0,
        monstersDefeated: 0,
        waves,
        currentWaveIndex: 0,
        outcome: 'ongoing',
        answeredQuestionIds: [],
        lastEvents: [],
        lastActionSequence: 0,
    };
}

export function getActiveMonster(state: BattleState): BattleMonster | null {
    return state.waves[state.currentWaveIndex] ?? null;
}

export function applyBattleAnswer(
    state: BattleState,
    event: BattleAnswerEvent,
): { state: BattleState; events: CombatEvent[]; applied: boolean } {
    if (state.outcome !== 'ongoing' || state.answeredQuestionIds.includes(event.questionId)) {
        return { state, events: [], applied: false };
    }

    const activeMonster = getActiveMonster(state);
    if (!activeMonster) {
        return { state, events: [], applied: false };
    }

    const events: CombatEvent[] = [];
    const answeredQuestionIds = [...state.answeredQuestionIds, event.questionId];
    const lastActionSequence = state.lastActionSequence + 1;

    if (event.isCorrect) {
        const streak = state.streak + 1;
        const bestStreak = Math.max(state.bestStreak, streak);
        const isCrit = streak >= BATTLE_CRIT_STREAK_THRESHOLD;
        const damage = isCrit ? BATTLE_CRIT_DAMAGE : BATTLE_BASE_DAMAGE;
        const criticalHits = state.criticalHits + (isCrit ? 1 : 0);
        const totalDamageDealt = state.totalDamageDealt + damage;

        events.push({
            kind: isCrit ? 'crit' : 'hit',
            questionId: event.questionId,
            damage,
            monsterName: activeMonster.name,
            streak,
        });

        let lives = state.lives;
        if (streak > 0 && streak % BATTLE_HEAL_STREAK_INTERVAL === 0 && lives < state.maxLives) {
            lives = Math.min(state.maxLives, lives + 1);
            events.push({
                kind: 'heal',
                questionId: event.questionId,
                streak,
                livesAfter: lives,
            });
        }

        const nextHp = Math.max(0, activeMonster.hp - damage);
        const waves = state.waves.map((monster, index) =>
            index === state.currentWaveIndex ? { ...monster, hp: nextHp } : monster,
        );

        let monstersDefeated = state.monstersDefeated;
        let currentWaveIndex = state.currentWaveIndex;
        let outcome: BattleOutcome = state.outcome;

        if (nextHp === 0) {
            monstersDefeated += 1;
            events.push({
                kind: 'monster_defeated',
                questionId: event.questionId,
                monsterName: activeMonster.name,
                streak,
            });

            if (currentWaveIndex < waves.length - 1) {
                currentWaveIndex += 1;
            } else {
                outcome = 'victory';
                events.push({
                    kind: 'victory',
                    questionId: event.questionId,
                    streak,
                    livesAfter: lives,
                });
            }
        }

        return {
            state: {
                ...state,
                lives,
                streak,
                bestStreak,
                totalDamageDealt,
                criticalHits,
                monstersDefeated,
                waves,
                currentWaveIndex,
                outcome,
                answeredQuestionIds,
                lastEvents: events,
                lastActionSequence,
            },
            events,
            applied: true,
        };
    }

    const lives = Math.max(0, state.lives - 1);
    events.push({
        kind: 'player_hit',
        questionId: event.questionId,
        monsterName: activeMonster.name,
        streak: 0,
        livesAfter: lives,
    });

    let outcome: BattleOutcome = state.outcome;
    if (lives === 0) {
        outcome = 'defeat';
        events.push({
            kind: 'defeat',
            questionId: event.questionId,
            monsterName: activeMonster.name,
            streak: 0,
            livesAfter: 0,
        });
    }

    return {
        state: {
            ...state,
            lives,
            streak: 0,
            outcome,
            answeredQuestionIds,
            lastEvents: events,
            lastActionSequence,
        },
        events,
        applied: true,
    };
}

export function reconcileBattleState(options: {
    questionCount: number;
    deckId: number;
    maxLives: BattleStartingLives;
    history: BattleAnswerEvent[];
    actionSequence?: number;
}): BattleState {
    const deduped: BattleAnswerEvent[] = [];
    const indexByQuestionId = new Map<number, number>();

    for (const entry of options.history) {
        const existingIndex = indexByQuestionId.get(entry.questionId);
        if (existingIndex === undefined) {
            indexByQuestionId.set(entry.questionId, deduped.length);
            deduped.push(entry);
        } else {
            deduped[existingIndex] = entry;
        }
    }

    let replayed = createBattleState({
        questionCount: options.questionCount,
        deckId: options.deckId,
        maxLives: options.maxLives,
    });

    for (const entry of deduped) {
        replayed = applyBattleAnswer(replayed, entry).state;
    }

    return {
        ...replayed,
        lastActionSequence: options.actionSequence ?? replayed.lastActionSequence,
    };
}

export function computeBattleRank(state: BattleState, accuracyPercent: number): BattleRank {
    if (state.outcome === 'defeat') {
        return 'C';
    }
    if (state.outcome === 'victory' && accuracyPercent >= 90 && state.lives === state.maxLives) {
        return 'S';
    }
    if (state.outcome === 'victory' && accuracyPercent >= 75) {
        return 'A';
    }
    if (accuracyPercent >= 50) {
        return 'B';
    }
    return 'C';
}

const SOUND_CUE_PRIORITY: ReadonlyArray<{ kind: CombatEventKind; cue: QuizSoundCue }> = [
    { kind: 'victory', cue: 'battle_victory' },
    { kind: 'defeat', cue: 'battle_defeat' },
    { kind: 'monster_defeated', cue: 'monster_defeated' },
    { kind: 'heal', cue: 'battle_heal' },
    { kind: 'crit', cue: 'battle_crit' },
    { kind: 'hit', cue: 'battle_hit' },
    { kind: 'player_hit', cue: 'battle_damage' },
];

export function resolveBattleSoundCue(events: CombatEvent[]): QuizSoundCue | null {
    for (const { kind, cue } of SOUND_CUE_PRIORITY) {
        if (events.some((event) => event.kind === kind)) {
            return cue;
        }
    }
    return null;
}
