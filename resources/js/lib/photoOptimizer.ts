export const MAX_PHOTOS_PER_DECK = 20;
export const MAX_PHOTO_DIMENSION = 1600;
export const JPEG_QUALITY = 0.85;

const DIRECT_UPLOAD_MIME_TYPES = new Set(['image/jpeg', 'image/png', 'image/webp']);

export interface OptimizedPhoto {
    id: string;
    file: File;
    previewUrl: string;
    originalName: string;
    originalBytes: number;
    optimizedBytes: number;
    width: number;
    height: number;
}

interface DecodedSource {
    draw: (ctx: CanvasRenderingContext2D, width: number, height: number) => void;
    width: number;
    height: number;
    cleanup: () => void;
}

async function decodeImageSource(file: File): Promise<DecodedSource> {
    if (typeof createImageBitmap === 'function') {
        try {
            const bitmap = await createImageBitmap(file);
            return {
                width: bitmap.width,
                height: bitmap.height,
                draw: (ctx, w, h) => ctx.drawImage(bitmap, 0, 0, w, h),
                cleanup: () => bitmap.close(),
            };
        } catch {
            // Fall back to HTMLImageElement for formats/codecs where createImageBitmap fails.
        }
    }

    const objectUrl = URL.createObjectURL(file);
    try {
        const img = await new Promise<HTMLImageElement>((resolve, reject) => {
            const el = new Image();
            el.onload = () => resolve(el);
            el.onerror = () => reject(new Error(`Could not decode image "${file.name}".`));
            el.src = objectUrl;
        });

        return {
            width: img.naturalWidth || img.width,
            height: img.naturalHeight || img.height,
            draw: (ctx, w, h) => ctx.drawImage(img, 0, 0, w, h),
            cleanup: () => URL.revokeObjectURL(objectUrl),
        };
    } catch (err) {
        URL.revokeObjectURL(objectUrl);
        throw err;
    }
}

export function toJpegFilename(originalName: string): string {
    const trimmed = originalName.trim();
    if (!trimmed) {
        return 'photo.jpg';
    }
    const base = trimmed.replace(/\.[^.]+$/, '');
    return `${base || 'photo'}.jpg`;
}

export function computeTargetDimensions(
    origWidth: number,
    origHeight: number,
    maxDimension: number = MAX_PHOTO_DIMENSION,
): { width: number; height: number } {
    const maxSide = Math.max(origWidth, origHeight);
    const scale = maxSide > maxDimension ? maxDimension / maxSide : 1;
    return {
        width: Math.max(1, Math.round(origWidth * scale)),
        height: Math.max(1, Math.round(origHeight * scale)),
    };
}

export function shouldKeepOriginalFile(params: {
    mimeType: string;
    origWidth: number;
    origHeight: number;
    originalBytes: number;
    compressedBytes: number;
    maxDimension?: number;
}): boolean {
    const maxDim = params.maxDimension ?? MAX_PHOTO_DIMENSION;
    return (
        DIRECT_UPLOAD_MIME_TYPES.has(params.mimeType) &&
        params.origWidth <= maxDim &&
        params.origHeight <= maxDim &&
        params.compressedBytes >= params.originalBytes * 0.9
    );
}

function createPhotoId(): string {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
        return crypto.randomUUID();
    }
    return `photo-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

export async function optimizePhotoForUpload(file: File): Promise<OptimizedPhoto> {
    const decoded = await decodeImageSource(file);

    try {
        const origWidth = decoded.width;
        const origHeight = decoded.height;
        if (origWidth <= 0 || origHeight <= 0) {
            throw new Error(`Image "${file.name}" has invalid dimensions.`);
        }

        const { width: targetWidth, height: targetHeight } = computeTargetDimensions(origWidth, origHeight);

        const canvas = document.createElement('canvas');
        canvas.width = targetWidth;
        canvas.height = targetHeight;

        const ctx = canvas.getContext('2d');
        if (!ctx) {
            throw new Error('Could not initialize canvas context for image optimization.');
        }

        // Fill with white so transparent PNGs do not render with black backgrounds when saved as JPEG.
        ctx.fillStyle = '#ffffff';
        ctx.fillRect(0, 0, targetWidth, targetHeight);
        decoded.draw(ctx, targetWidth, targetHeight);

        const jpegBlob = await new Promise<Blob>((resolve, reject) => {
            canvas.toBlob(
                (blob) => {
                    if (blob) {
                        resolve(blob);
                    } else {
                        reject(new Error(`Failed to compress "${file.name}".`));
                    }
                },
                'image/jpeg',
                JPEG_QUALITY,
            );
        });

        const keepOriginal = shouldKeepOriginalFile({
            mimeType: file.type,
            origWidth,
            origHeight,
            originalBytes: file.size,
            compressedBytes: jpegBlob.size,
        });

        const finalFile = keepOriginal
            ? file
            : new File([jpegBlob], toJpegFilename(file.name), {
                  type: 'image/jpeg',
                  lastModified: file.lastModified || Date.now(),
              });

        return {
            id: createPhotoId(),
            file: finalFile,
            previewUrl: URL.createObjectURL(finalFile),
            originalName: file.name,
            originalBytes: file.size,
            optimizedBytes: finalFile.size,
            width: keepOriginal ? origWidth : targetWidth,
            height: keepOriginal ? origHeight : targetHeight,
        };
    } finally {
        decoded.cleanup();
    }
}

export function formatBytes(bytes: number): string {
    if (bytes < 1024) {
        return `${bytes} B`;
    }
    const kb = bytes / 1024;
    if (kb < 1024) {
        return `${kb.toFixed(kb >= 100 ? 0 : 1)} KB`;
    }
    const mb = kb / 1024;
    return `${mb.toFixed(mb >= 10 ? 1 : 2)} MB`;
}
