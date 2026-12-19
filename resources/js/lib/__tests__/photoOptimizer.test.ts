import { describe, expect, it } from 'vite-plus/test';

import {
    MAX_PHOTO_DIMENSION,
    computeTargetDimensions,
    formatBytes,
    shouldKeepOriginalFile,
    toJpegFilename,
} from '@/lib/photoOptimizer';

describe('photoOptimizer pure helpers', () => {
    it('computes scaled dimensions respecting max photo dimension', () => {
        expect(computeTargetDimensions(1200, 800)).toEqual({ width: 1200, height: 800 });
        expect(computeTargetDimensions(3200, 1600)).toEqual({
            width: MAX_PHOTO_DIMENSION,
            height: 800,
        });
        expect(computeTargetDimensions(1000, 4000)).toEqual({
            width: 400,
            height: MAX_PHOTO_DIMENSION,
        });
    });

    it('normalizes filenames to .jpg and formats byte sizes', () => {
        expect(toJpegFilename('lecture-notes.png')).toBe('lecture-notes.jpg');
        expect(toJpegFilename('   ')).toBe('photo.jpg');
        expect(formatBytes(512)).toBe('512 B');
        expect(formatBytes(1536)).toBe('1.5 KB');
        expect(formatBytes(2 * 1024 * 1024)).toBe('2.00 MB');
    });

    it('decides when to keep original uploaded image bytes', () => {
        expect(
            shouldKeepOriginalFile({
                mimeType: 'image/jpeg',
                origWidth: 1200,
                origHeight: 900,
                originalBytes: 100_000,
                compressedBytes: 95_000,
            }),
        ).toBe(true);

        expect(
            shouldKeepOriginalFile({
                mimeType: 'image/jpeg',
                origWidth: 2400,
                origHeight: 1800,
                originalBytes: 100_000,
                compressedBytes: 95_000,
            }),
        ).toBe(false);

        expect(
            shouldKeepOriginalFile({
                mimeType: 'image/gif',
                origWidth: 800,
                origHeight: 600,
                originalBytes: 100_000,
                compressedBytes: 95_000,
            }),
        ).toBe(false);
    });
});
