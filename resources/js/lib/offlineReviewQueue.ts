import type { ReviewRating } from '@/types/gabay';

const DB_NAME = 'gabayai-offline-v1';
const STORE_NAME = 'pending_reviews';
const DB_VERSION = 1;
const FALLBACK_STORAGE_KEY = 'gabayai:offline-review-queue:v1';

export interface PendingReviewRecord {
    id: string;
    flashcardId: number;
    deckId: number;
    rating: ReviewRating;
    queuedAt: string;
    sequence: number;
}

export interface ReviewQueueStorage {
    getAll(): Promise<PendingReviewRecord[]>;
    put(record: PendingReviewRecord): Promise<void>;
    remove(id: string): Promise<void>;
    clear(): Promise<void>;
}

export interface ReplaySubmitResult {
    status: number;
    ok: boolean;
}

export interface ReplayOutcome {
    syncedCount: number;
    droppedCount: number;
    remainingCount: number;
    stoppedReason: 'completed' | 'offline' | 'auth' | 'server_error';
}

function sortChronologically(records: PendingReviewRecord[]): PendingReviewRecord[] {
    return [...records].sort((a, b) => {
        if (a.sequence !== b.sequence) {
            return a.sequence - b.sequence;
        }
        return a.queuedAt.localeCompare(b.queuedAt) || a.id.localeCompare(b.id);
    });
}

export function createMemoryReviewQueueStorage(initial: PendingReviewRecord[] = []): ReviewQueueStorage {
    const items = new Map<string, PendingReviewRecord>();
    for (const item of initial) {
        items.set(item.id, { ...item });
    }

    return {
        async getAll() {
            return sortChronologically(Array.from(items.values()));
        },
        async put(record) {
            items.set(record.id, { ...record });
        },
        async remove(id) {
            items.delete(id);
        },
        async clear() {
            items.clear();
        },
    };
}

function createLocalStorageFallback(): ReviewQueueStorage {
    function readAll(): PendingReviewRecord[] {
        if (typeof window === 'undefined' || !window.localStorage) {
            return [];
        }
        try {
            const raw = window.localStorage.getItem(FALLBACK_STORAGE_KEY);
            if (!raw) return [];
            const parsed = JSON.parse(raw) as unknown;
            if (!Array.isArray(parsed)) return [];
            return sortChronologically(parsed as PendingReviewRecord[]);
        } catch {
            return [];
        }
    }

    function writeAll(records: PendingReviewRecord[]): void {
        if (typeof window === 'undefined' || !window.localStorage) {
            return;
        }
        try {
            window.localStorage.setItem(FALLBACK_STORAGE_KEY, JSON.stringify(records));
        } catch {
            // Ignore quota errors in fallback mode.
        }
    }

    return {
        async getAll() {
            return readAll();
        },
        async put(record) {
            const existing = readAll().filter((item) => item.id !== record.id);
            existing.push(record);
            writeAll(sortChronologically(existing));
        },
        async remove(id) {
            writeAll(readAll().filter((item) => item.id !== id));
        },
        async clear() {
            if (typeof window !== 'undefined' && window.localStorage) {
                window.localStorage.removeItem(FALLBACK_STORAGE_KEY);
            }
        },
    };
}

function openReviewDb(): Promise<IDBDatabase> {
    return new Promise((resolve, reject) => {
        const request = window.indexedDB.open(DB_NAME, DB_VERSION);
        request.onupgradeneeded = () => {
            const db = request.result;
            if (!db.objectStoreNames.contains(STORE_NAME)) {
                db.createObjectStore(STORE_NAME, { keyPath: 'id' });
            }
        };
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error ?? new Error('Failed to open IndexedDB'));
    });
}

function createIndexedDbStorage(): ReviewQueueStorage {
    return {
        async getAll() {
            const db = await openReviewDb();
            try {
                return await new Promise<PendingReviewRecord[]>((resolve, reject) => {
                    const tx = db.transaction(STORE_NAME, 'readonly');
                    const store = tx.objectStore(STORE_NAME);
                    const req = store.getAll();
                    req.onsuccess = () => resolve(sortChronologically((req.result as PendingReviewRecord[]) ?? []));
                    req.onerror = () => reject(req.error ?? new Error('Failed to read pending reviews'));
                });
            } finally {
                db.close();
            }
        },
        async put(record) {
            const db = await openReviewDb();
            try {
                await new Promise<void>((resolve, reject) => {
                    const tx = db.transaction(STORE_NAME, 'readwrite');
                    tx.objectStore(STORE_NAME).put(record);
                    tx.oncomplete = () => resolve();
                    tx.onerror = () => reject(tx.error ?? new Error('Failed to store pending review'));
                });
            } finally {
                db.close();
            }
        },
        async remove(id) {
            const db = await openReviewDb();
            try {
                await new Promise<void>((resolve, reject) => {
                    const tx = db.transaction(STORE_NAME, 'readwrite');
                    tx.objectStore(STORE_NAME).delete(id);
                    tx.oncomplete = () => resolve();
                    tx.onerror = () => reject(tx.error ?? new Error('Failed to remove pending review'));
                });
            } finally {
                db.close();
            }
        },
        async clear() {
            const db = await openReviewDb();
            try {
                await new Promise<void>((resolve, reject) => {
                    const tx = db.transaction(STORE_NAME, 'readwrite');
                    tx.objectStore(STORE_NAME).clear();
                    tx.oncomplete = () => resolve();
                    tx.onerror = () => reject(tx.error ?? new Error('Failed to clear pending reviews'));
                });
            } finally {
                db.close();
            }
        },
    };
}

let cachedDefaultStorage: ReviewQueueStorage | null = null;

export function defaultReviewQueueStorage(): ReviewQueueStorage {
    if (cachedDefaultStorage) {
        return cachedDefaultStorage;
    }

    if (typeof window !== 'undefined' && 'indexedDB' in window) {
        const idb = createIndexedDbStorage();
        const fallback = createLocalStorageFallback();
        cachedDefaultStorage = {
            async getAll() {
                try {
                    return await idb.getAll();
                } catch {
                    return await fallback.getAll();
                }
            },
            async put(record) {
                try {
                    await idb.put(record);
                } catch {
                    await fallback.put(record);
                }
            },
            async remove(id) {
                try {
                    await idb.remove(id);
                } catch {
                    await fallback.remove(id);
                }
            },
            async clear() {
                try {
                    await idb.clear();
                } catch {
                    await fallback.clear();
                }
            },
        };
        return cachedDefaultStorage;
    }

    cachedDefaultStorage = createLocalStorageFallback();
    return cachedDefaultStorage;
}

function createReviewId(): string {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
        return crypto.randomUUID();
    }
    return `rev-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

let localSequenceCounter = 0;

export async function enqueueOfflineReview(
    input: {
        flashcardId: number;
        deckId: number;
        rating: ReviewRating;
        queuedAt?: string;
    },
    storage: ReviewQueueStorage = defaultReviewQueueStorage(),
): Promise<PendingReviewRecord> {
    const existing = await storage.getAll();
    const maxSeq = existing.reduce((max, item) => Math.max(max, item.sequence), 0);
    localSequenceCounter = Math.max(localSequenceCounter + 1, maxSeq + 1);

    const record: PendingReviewRecord = {
        id: createReviewId(),
        flashcardId: input.flashcardId,
        deckId: input.deckId,
        rating: input.rating,
        queuedAt: input.queuedAt ?? new Date().toISOString(),
        sequence: localSequenceCounter,
    };

    await storage.put(record);
    return record;
}

export async function listOfflineReviews(
    storage: ReviewQueueStorage = defaultReviewQueueStorage(),
): Promise<PendingReviewRecord[]> {
    return storage.getAll();
}

export async function countOfflineReviews(storage: ReviewQueueStorage = defaultReviewQueueStorage()): Promise<number> {
    const items = await storage.getAll();
    return items.length;
}

export async function removeOfflineReview(
    id: string,
    storage: ReviewQueueStorage = defaultReviewQueueStorage(),
): Promise<void> {
    await storage.remove(id);
}

export async function clearOfflineReviews(storage: ReviewQueueStorage = defaultReviewQueueStorage()): Promise<void> {
    await storage.clear();
}

export function isLikelyNetworkError(error: unknown): boolean {
    if (typeof navigator !== 'undefined' && navigator.onLine === false) {
        return true;
    }
    if (error instanceof TypeError) {
        return true;
    }
    if (error instanceof Error) {
        const msg = error.message.toLowerCase();
        return (
            msg.includes('failed to fetch') ||
            msg.includes('networkerror') ||
            msg.includes('network error') ||
            msg.includes('load failed') ||
            msg.includes('err_internet_disconnected')
        );
    }
    return false;
}

export async function replayOfflineReviews(
    submit: (record: PendingReviewRecord) => Promise<ReplaySubmitResult>,
    storage: ReviewQueueStorage = defaultReviewQueueStorage(),
): Promise<ReplayOutcome> {
    const queue = await storage.getAll();
    let syncedCount = 0;
    let droppedCount = 0;

    for (let idx = 0; idx < queue.length; idx += 1) {
        const record = queue[idx];
        try {
            const res = await submit(record);
            if (res.ok) {
                await storage.remove(record.id);
                syncedCount += 1;
                continue;
            }

            if (res.status === 401 || res.status === 419) {
                return {
                    syncedCount,
                    droppedCount,
                    remainingCount: queue.length - idx,
                    stoppedReason: 'auth',
                };
            }

            // Drop permanently invalid/deleted/unowned items so one stale record does not block newer reviews.
            if (res.status === 403 || res.status === 404 || res.status === 422) {
                await storage.remove(record.id);
                droppedCount += 1;
                continue;
            }

            return {
                syncedCount,
                droppedCount,
                remainingCount: queue.length - idx,
                stoppedReason: 'server_error',
            };
        } catch {
            return {
                syncedCount,
                droppedCount,
                remainingCount: queue.length - idx,
                stoppedReason: 'offline',
            };
        }
    }

    return {
        syncedCount,
        droppedCount,
        remainingCount: 0,
        stoppedReason: 'completed',
    };
}
