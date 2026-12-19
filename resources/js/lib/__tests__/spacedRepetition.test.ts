import { describe, expect, it } from 'vite-plus/test';

import {
    DEFAULT_EASE_FACTOR,
    MAX_INTERVAL_DAYS,
    MIN_EASE_FACTOR,
    formatIntervalLabel,
    previewCardSchedule,
} from '@/lib/spacedRepetition';

describe('spacedRepetition previewCardSchedule', () => {
    it('follows SM-2 progression for Good ratings', () => {
        const first = previewCardSchedule(
            { ease_factor: DEFAULT_EASE_FACTOR, interval_days: 0, repetitions: 0 },
            'good',
        );
        expect(first.repetitions).toBe(1);
        expect(first.intervalDays).toBe(1);
        expect(first.easeFactor).toBe(2.5);
        expect(first.label).toBe('1d');

        const second = previewCardSchedule(
            { ease_factor: first.easeFactor, interval_days: first.intervalDays, repetitions: first.repetitions },
            'good',
        );
        expect(second.repetitions).toBe(2);
        expect(second.intervalDays).toBe(6);
        expect(second.label).toBe('6d');

        const third = previewCardSchedule(
            { ease_factor: second.easeFactor, interval_days: second.intervalDays, repetitions: second.repetitions },
            'good',
        );
        expect(third.repetitions).toBe(3);
        expect(third.intervalDays).toBe(15);
        expect(third.label).toBe('15d');
    });

    it('resets repetitions and requeues for 10m on Again', () => {
        const result = previewCardSchedule({ ease_factor: 2.3, interval_days: 14, repetitions: 4 }, 'again');
        expect(result.repetitions).toBe(0);
        expect(result.intervalDays).toBe(0);
        expect(result.requeueMinutes).toBe(10);
        expect(result.easeFactor).toBeLessThan(2.3);
        expect(result.easeFactor).toBeGreaterThanOrEqual(MIN_EASE_FACTOR);
        expect(result.label).toBe('10m');
    });

    it('never drops ease factor below MIN_EASE_FACTOR', () => {
        let state = { ease_factor: 1.35, interval_days: 1, repetitions: 1 };
        for (let i = 0; i < 5; i += 1) {
            const next = previewCardSchedule(state, 'again');
            expect(next.easeFactor).toBeGreaterThanOrEqual(MIN_EASE_FACTOR);
            state = {
                ease_factor: next.easeFactor,
                interval_days: next.intervalDays,
                repetitions: next.repetitions,
            };
        }
        expect(state.ease_factor).toBe(MIN_EASE_FACTOR);
    });

    it('orders Hard < Good < Easy intervals on mature cards and clamps max interval', () => {
        const mature = { ease_factor: 2.5, interval_days: 10, repetitions: 3 };
        const hard = previewCardSchedule(mature, 'hard');
        const good = previewCardSchedule(mature, 'good');
        const easy = previewCardSchedule(mature, 'easy');

        expect(hard.intervalDays).toBeLessThan(good.intervalDays);
        expect(good.intervalDays).toBeLessThan(easy.intervalDays);

        const clamped = previewCardSchedule({ ease_factor: 3.0, interval_days: 30_000, repetitions: 10 }, 'easy');
        expect(clamped.intervalDays).toBe(MAX_INTERVAL_DAYS);
    });

    it('formats interval labels across minutes, days, months, and years', () => {
        expect(formatIntervalLabel(0, 10)).toBe('10m');
        expect(formatIntervalLabel(6)).toBe('6d');
        expect(formatIntervalLabel(60)).toBe('2mo');
        expect(formatIntervalLabel(400)).toBe('1.1y');
    });

    it('schedules initial and subsequent reviews under FSRS-4.5', () => {
        const brandNew = { ease_factor: DEFAULT_EASE_FACTOR, interval_days: 0, repetitions: 0 };
        const goodInit = previewCardSchedule(brandNew, 'good', 'fsrs');
        expect(goodInit.repetitions).toBe(1);
        expect(goodInit.intervalDays).toBe(3);
        expect(goodInit.fsrsStability).toBe(3.13);
        expect(goodInit.fsrsDifficulty).toBe(5.31);
        expect(goodInit.fsrsLapses).toBe(0);

        const easyInit = previewCardSchedule(brandNew, 'easy', 'fsrs');
        expect(easyInit.intervalDays).toBeGreaterThan(goodInit.intervalDays);

        const againInit = previewCardSchedule(brandNew, 'again', 'fsrs');
        expect(againInit.intervalDays).toBe(0);
        expect(againInit.repetitions).toBe(0);
        expect(againInit.fsrsLapses).toBe(1);
        expect(againInit.requeueMinutes).toBe(10);

        const fiveDaysAgo = new Date(Date.now() - 5 * 86_400_000).toISOString();
        const recall = previewCardSchedule(
            {
                ease_factor: 2.5,
                interval_days: 3,
                repetitions: 1,
                fsrs_stability: 3.13,
                fsrs_difficulty: 5.3,
                fsrs_lapses: 0,
                last_reviewed_at: fiveDaysAgo,
            },
            'good',
            'fsrs',
        );
        expect(recall.intervalDays).toBeGreaterThan(3);
        expect(recall.fsrsStability ?? 0).toBeGreaterThan(3.13);

        const lapse = previewCardSchedule(
            {
                ease_factor: 2.5,
                interval_days: 10,
                repetitions: 3,
                fsrs_stability: 10,
                fsrs_difficulty: 5,
                fsrs_lapses: 0,
                last_reviewed_at: fiveDaysAgo,
            },
            'again',
            'fsrs',
        );
        expect(lapse.intervalDays).toBe(0);
        expect(lapse.repetitions).toBe(0);
        expect(lapse.fsrsLapses).toBe(1);
        expect(lapse.fsrsStability ?? 999).toBeLessThanOrEqual(10);
    });
});
