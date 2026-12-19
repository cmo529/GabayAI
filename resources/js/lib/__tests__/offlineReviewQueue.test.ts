import { describe, expect, it } from 'vite-plus/test';

import {
    countOfflineReviews,
    createMemoryReviewQueueStorage,
    enqueueOfflineReview,
    listOfflineReviews,
    removeOfflineReview,
    replayOfflineReviews,
} from '@/lib/offlineReviewQueue';

describe('offlineReviewQueue', () => {
    it('enqueues and lists reviews in chronological order', async () => {
        const storage = createMemoryReviewQueueStorage();
        const first = await enqueueOfflineReview(
            { flashcardId: 10, deckId: 1, rating: 'good', queuedAt: '2026-12-13T10:00:00Z' },
            storage,
        );
        const second = await enqueueOfflineReview(
            { flashcardId: 11, deckId: 1, rating: 'again', queuedAt: '2026-12-13T10:01:00Z' },
            storage,
        );

        expect(await countOfflineReviews(storage)).toBe(2);
        const all = await listOfflineReviews(storage);
        expect(all.map((item) => item.id)).toEqual([first.id, second.id]);

        await removeOfflineReview(first.id, storage);
        expect(await countOfflineReviews(storage)).toBe(1);
    });

    it('replays reviews chronologically, drops stale 404/422 items, and halts on network or auth errors', async () => {
        const storage = createMemoryReviewQueueStorage();
        const r1 = await enqueueOfflineReview({ flashcardId: 1, deckId: 1, rating: 'good' }, storage);
        const r2 = await enqueueOfflineReview({ flashcardId: 2, deckId: 1, rating: 'hard' }, storage);
        const r3 = await enqueueOfflineReview({ flashcardId: 3, deckId: 1, rating: 'easy' }, storage);
        const r4 = await enqueueOfflineReview({ flashcardId: 4, deckId: 1, rating: 'again' }, storage);

        const attempted: number[] = [];
        const firstPass = await replayOfflineReviews(async (record) => {
            attempted.push(record.flashcardId);
            if (record.id === r1.id) return { status: 200, ok: true };
            if (record.id === r2.id) return { status: 404, ok: false };
            if (record.id === r3.id) throw new TypeError('Failed to fetch');
            return { status: 200, ok: true };
        }, storage);

        expect(attempted).toEqual([1, 2, 3]);
        expect(firstPass).toEqual({
            syncedCount: 1,
            droppedCount: 1,
            remainingCount: 2,
            stoppedReason: 'offline',
        });

        // Remaining items r3 and r4 replay cleanly once back online
        const secondPass = await replayOfflineReviews(async () => ({ status: 200, ok: true }), storage);
        expect(secondPass).toEqual({
            syncedCount: 2,
            droppedCount: 0,
            remainingCount: 0,
            stoppedReason: 'completed',
        });
        expect((await listOfflineReviews(storage)).map((item) => item.id)).toEqual([]);
        expect(r4.flashcardId).toBe(4);
    });

    it('halts on 401/419 auth responses without losing remaining items', async () => {
        const storage = createMemoryReviewQueueStorage();
        await enqueueOfflineReview({ flashcardId: 100, deckId: 2, rating: 'good' }, storage);

        const outcome = await replayOfflineReviews(async () => ({ status: 401, ok: false }), storage);
        expect(outcome).toEqual({
            syncedCount: 0,
            droppedCount: 0,
            remainingCount: 1,
            stoppedReason: 'auth',
        });
        expect(await countOfflineReviews(storage)).toBe(1);
    });
});
