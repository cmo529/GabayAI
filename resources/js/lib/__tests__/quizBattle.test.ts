import { describe, expect, it } from 'vite-plus/test';

import {
    applyBattleAnswer,
    BATTLE_BASE_DAMAGE,
    BATTLE_CRIT_DAMAGE,
    BATTLE_LIVES_OPTIONS,
    computeBattleRank,
    createBattleState,
    generateMonsterWave,
    getActiveMonster,
    MONSTER_ROSTER,
    reconcileBattleState,
    resolveBattleSoundCue,
} from '@/lib/quizBattle';

describe('quizBattle engine', () => {
    it('defines frozen lives options and 6 study-themed monsters', () => {
        expect(BATTLE_LIVES_OPTIONS.map((option) => option.value)).toEqual([3, 5, 1]);
        expect(MONSTER_ROSTER).toHaveLength(6);
        expect(MONSTER_ROSTER.map((m) => m.id)).toEqual([
            'syntax_slime',
            'procrastination_golem',
            'amnesia_wraith',
            'brain_fog_mimic',
            'exam_hydra',
            'deadline_drake',
        ]);
    });

    it('generates waves and scales HP deterministically for empty, short, medium, and long quizzes', () => {
        expect(generateMonsterWave(0, 42)).toEqual([]);
        expect(generateMonsterWave(-3, 42)).toEqual([]);

        for (let n = 1; n <= 5; n += 1) {
            const wave = generateMonsterWave(n, 7);
            expect(wave).toHaveLength(1);
            expect(wave[0].tier).toBe('boss');
            expect(wave[0].waveNumber).toBe(1);
            expect(wave[0].maxHp).toBe(n * 20);
            expect(wave[0].hp).toBe(n * 20);
        }

        for (const n of [6, 8, 10, 14, 20, 30]) {
            const wave = generateMonsterWave(n, 12);
            const expectedTotalHp = Math.max(1, Math.ceil(n * 0.85)) * 20;
            const expectedMinionCount = Math.max(1, Math.min(4, Math.floor((n - 2) / 3)));

            expect(wave).toHaveLength(expectedMinionCount + 1);
            expect(wave.reduce((sum, monster) => sum + monster.maxHp, 0)).toBe(expectedTotalHp);

            const boss = wave[wave.length - 1];
            expect(boss.tier).toBe('boss');
            expect(boss.maxHp).toBeGreaterThanOrEqual(40);
            expect(boss.maxHp % 10).toBe(0);

            const minions = wave.slice(0, -1);
            for (const minion of minions) {
                expect(minion.tier).toBe('minion');
                expect(minion.maxHp).toBeGreaterThanOrEqual(20);
                expect(minion.maxHp % 10).toBe(0);
            }

            for (let i = 1; i < wave.length; i += 1) {
                expect(wave[i].id).not.toBe(wave[i - 1].id);
                expect(wave[i].waveNumber).toBe(i + 1);
            }
        }

        expect(generateMonsterWave(15, 99)).toEqual(generateMonsterWave(15, 99));
        expect(generateMonsterWave(15, 99)[0].id).not.toBe(generateMonsterWave(15, 100)[0].id);
    });

    it('deals standard hits, 3+ streak crits, and 5-streak heals capped at maxLives', () => {
        let state = createBattleState({ questionCount: 10, deckId: 5, maxLives: 3 });

        // First two correct answers -> standard damage (20 each)
        let res = applyBattleAnswer(state, { questionId: 1, isCorrect: true });
        state = res.state;
        expect(res.applied).toBe(true);
        expect(res.events[0]).toMatchObject({ kind: 'hit', damage: BATTLE_BASE_DAMAGE, streak: 1 });
        expect(state.criticalHits).toBe(0);

        res = applyBattleAnswer(state, { questionId: 2, isCorrect: true });
        state = res.state;
        expect(res.events[0]).toMatchObject({ kind: 'hit', damage: BATTLE_BASE_DAMAGE, streak: 2 });

        // Lose one heart so the 5-streak heal can visibly trigger later
        res = applyBattleAnswer(state, { questionId: 3, isCorrect: false });
        state = res.state;
        expect(state.lives).toBe(2);
        expect(state.streak).toBe(0);
        expect(res.events).toEqual([
            expect.objectContaining({ kind: 'player_hit', questionId: 3, streak: 0, livesAfter: 2 }),
        ]);

        // Build a 5-hit streak: hits 1 & 2 normal, 3, 4, 5 crit, hit 5 also heals 2 -> 3
        state = applyBattleAnswer(state, { questionId: 4, isCorrect: true }).state; // streak 1 (20)
        state = applyBattleAnswer(state, { questionId: 5, isCorrect: true }).state; // streak 2 (20)
        res = applyBattleAnswer(state, { questionId: 6, isCorrect: true }); // streak 3 (30 crit)
        state = res.state;
        expect(res.events.some((event) => event.kind === 'crit' && event.damage === BATTLE_CRIT_DAMAGE)).toBe(true);
        expect(state.criticalHits).toBe(1);

        state = applyBattleAnswer(state, { questionId: 7, isCorrect: true }).state; // streak 4 (30 crit)
        res = applyBattleAnswer(state, { questionId: 8, isCorrect: true }); // streak 5 (30 crit + heal)
        state = res.state;
        expect(res.events.some((event) => event.kind === 'crit')).toBe(true);
        expect(res.events.some((event) => event.kind === 'heal' && event.livesAfter === 3)).toBe(true);
        expect(state.lives).toBe(3);
        expect(state.bestStreak).toBe(5);

        // Verify heal is capped when already at maxLives
        let fullLifeState = createBattleState({ questionCount: 10, deckId: 5, maxLives: 3 });
        for (let q = 1; q <= 5; q += 1) {
            const step = applyBattleAnswer(fullLifeState, { questionId: q, isCorrect: true });
            fullLifeState = step.state;
            if (q === 5) {
                expect(step.events.some((event) => event.kind === 'heal')).toBe(false);
                expect(fullLifeState.lives).toBe(3);
            }
        }
    });

    it('advances across waves to Final Boss victory and handles 0-heart defeat including Sudden Death', () => {
        // 6-question quiz: 120 total HP (1 minion 70 HP, 1 boss 50 HP)
        let state = createBattleState({ questionCount: 6, deckId: 3, maxLives: 3 });
        const initialMinion = getActiveMonster(state);
        expect(initialMinion?.tier).toBe('minion');

        // 20 + 20 + 30 = 70 -> defeats minion and advances to boss
        state = applyBattleAnswer(state, { questionId: 1, isCorrect: true }).state;
        state = applyBattleAnswer(state, { questionId: 2, isCorrect: true }).state;
        const minionKo = applyBattleAnswer(state, { questionId: 3, isCorrect: true });
        state = minionKo.state;
        expect(minionKo.events.some((event) => event.kind === 'monster_defeated')).toBe(true);
        expect(minionKo.events.some((event) => event.kind === 'victory')).toBe(false);
        expect(state.monstersDefeated).toBe(1);
        expect(getActiveMonster(state)?.tier).toBe('boss');

        // 30 + 30 = 60 >= 50 -> defeats boss and triggers victory
        state = applyBattleAnswer(state, { questionId: 4, isCorrect: true }).state;
        const victoryStep = applyBattleAnswer(state, { questionId: 5, isCorrect: true });
        state = victoryStep.state;
        expect(state.outcome).toBe('victory');
        expect(state.monstersDefeated).toBe(2);
        expect(victoryStep.events.some((event) => event.kind === 'monster_defeated')).toBe(true);
        expect(victoryStep.events.some((event) => event.kind === 'victory')).toBe(true);

        // Sudden Death (1 heart): single wrong answer immediately defeats
        const suddenDeath = createBattleState({ questionCount: 4, deckId: 9, maxLives: 1 });
        const defeatStep = applyBattleAnswer(suddenDeath, { questionId: 100, isCorrect: false });
        expect(defeatStep.state.lives).toBe(0);
        expect(defeatStep.state.outcome).toBe('defeat');
        expect(defeatStep.events.map((event) => event.kind)).toEqual(['player_hit', 'defeat']);
    });

    it('reconciles short-answer AI re-grades cleanly and reverses defeat without double-triggering', () => {
        const beforeRegrade = reconcileBattleState({
            questionCount: 3,
            deckId: 4,
            maxLives: 1,
            history: [{ questionId: 10, isCorrect: false }],
        });
        expect(beforeRegrade.outcome).toBe('defeat');
        expect(beforeRegrade.lives).toBe(0);
        expect(beforeRegrade.totalDamageDealt).toBe(0);

        const afterRegrade = reconcileBattleState({
            questionCount: 3,
            deckId: 4,
            maxLives: 1,
            history: [
                { questionId: 10, isCorrect: false },
                { questionId: 10, isCorrect: true },
            ],
            actionSequence: 7,
        });
        expect(afterRegrade.outcome).toBe('ongoing');
        expect(afterRegrade.lives).toBe(1);
        expect(afterRegrade.totalDamageDealt).toBe(20);
        expect(afterRegrade.answeredQuestionIds).toEqual([10]);
        expect(afterRegrade.lastActionSequence).toBe(7);
        expect(afterRegrade.lastEvents).toEqual([
            expect.objectContaining({ kind: 'hit', questionId: 10, damage: 20, streak: 1 }),
        ]);

        // Re-evaluating the same question after a second answer keeps its original chronological slot
        const multiRegrade = reconcileBattleState({
            questionCount: 4,
            deckId: 4,
            maxLives: 3,
            history: [
                { questionId: 1, isCorrect: false },
                { questionId: 2, isCorrect: true },
                { questionId: 1, isCorrect: true },
            ],
        });
        expect(multiRegrade.lives).toBe(3);
        expect(multiRegrade.streak).toBe(2);
        expect(multiRegrade.totalDamageDealt).toBe(40);
        expect(multiRegrade.answeredQuestionIds).toEqual([1, 2]);
    });

    it('guards against duplicate questionIds and locks state after outcome is decided', () => {
        let state = createBattleState({ questionCount: 2, deckId: 1, maxLives: 3 });

        const first = applyBattleAnswer(state, { questionId: 1, isCorrect: true });
        state = first.state;
        expect(first.applied).toBe(true);
        expect(state.lastActionSequence).toBe(1);

        const duplicate = applyBattleAnswer(state, { questionId: 1, isCorrect: true });
        expect(duplicate.applied).toBe(false);
        expect(duplicate.events).toEqual([]);
        expect(duplicate.state).toBe(state);

        // Defeat the 40 HP boss on question 2
        const win = applyBattleAnswer(state, { questionId: 2, isCorrect: true });
        state = win.state;
        expect(state.outcome).toBe('victory');
        expect(state.lastActionSequence).toBe(2);

        const postOutcome = applyBattleAnswer(state, { questionId: 3, isCorrect: false });
        expect(postOutcome.applied).toBe(false);
        expect(postOutcome.events).toEqual([]);
        expect(postOutcome.state).toBe(state);
    });

    it('computes battle ranks and resolves sound cue priority', () => {
        const flawlessVictory = {
            ...createBattleState({ questionCount: 3, deckId: 1, maxLives: 3 }),
            outcome: 'victory' as const,
            lives: 3,
        };
        expect(computeBattleRank(flawlessVictory, 100)).toBe('S');
        expect(computeBattleRank(flawlessVictory, 90)).toBe('S');
        expect(computeBattleRank(flawlessVictory, 85)).toBe('A');

        const bruisedVictory = { ...flawlessVictory, lives: 1 };
        expect(computeBattleRank(bruisedVictory, 95)).toBe('A');
        expect(computeBattleRank(bruisedVictory, 75)).toBe('A');
        expect(computeBattleRank(bruisedVictory, 60)).toBe('B');
        expect(computeBattleRank(bruisedVictory, 40)).toBe('C');

        const defeated = { ...flawlessVictory, outcome: 'defeat' as const, lives: 0 };
        expect(computeBattleRank(defeated, 90)).toBe('C');

        expect(resolveBattleSoundCue([])).toBeNull();
        expect(resolveBattleSoundCue([{ kind: 'player_hit', questionId: 1 }])).toBe('battle_damage');
        expect(
            resolveBattleSoundCue([
                { kind: 'player_hit', questionId: 1 },
                { kind: 'hit', questionId: 1 },
            ]),
        ).toBe('battle_hit');
        expect(
            resolveBattleSoundCue([
                { kind: 'hit', questionId: 1 },
                { kind: 'crit', questionId: 1 },
            ]),
        ).toBe('battle_crit');
        expect(
            resolveBattleSoundCue([
                { kind: 'crit', questionId: 1 },
                { kind: 'heal', questionId: 1 },
            ]),
        ).toBe('battle_heal');
        expect(
            resolveBattleSoundCue([
                { kind: 'heal', questionId: 1 },
                { kind: 'monster_defeated', questionId: 1 },
            ]),
        ).toBe('monster_defeated');
        expect(
            resolveBattleSoundCue([
                { kind: 'monster_defeated', questionId: 1 },
                { kind: 'defeat', questionId: 1 },
            ]),
        ).toBe('battle_defeat');
        expect(
            resolveBattleSoundCue([
                { kind: 'defeat', questionId: 1 },
                { kind: 'victory', questionId: 1 },
            ]),
        ).toBe('battle_victory');
    });

    it('creates isolated fresh battle state for new sessions after a toggle-off reset', () => {
        const firstSession = createBattleState({ questionCount: 5, deckId: 2, maxLives: 3 });
        const mutatedSession = applyBattleAnswer(firstSession, { questionId: 1, isCorrect: false }).state;
        expect(mutatedSession.lives).toBe(2);

        const freshSession = createBattleState({ questionCount: 5, deckId: 2, maxLives: 5 });
        expect(freshSession.lives).toBe(5);
        expect(freshSession.maxLives).toBe(5);
        expect(freshSession.streak).toBe(0);
        expect(freshSession.totalDamageDealt).toBe(0);
        expect(freshSession.answeredQuestionIds).toEqual([]);
        expect(freshSession.lastActionSequence).toBe(0);
        expect(freshSession.waves[0].hp).toBe(100);
        expect(mutatedSession.lives).toBe(2);
    });
});
