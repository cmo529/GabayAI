import { describe, expect, it } from 'vite-plus/test';

import { buildHeatmapWeeks, buildTrendPolylinePoints, heatmapIntensityLevel } from '@/lib/analytics';

describe('analytics helpers', () => {
    it('computes heatmap intensity levels across quartiles', () => {
        expect(heatmapIntensityLevel(0, 20)).toBe(0);
        expect(heatmapIntensityLevel(5, 0)).toBe(0);
        expect(heatmapIntensityLevel(1, 20)).toBe(1);
        expect(heatmapIntensityLevel(5, 20)).toBe(2);
        expect(heatmapIntensityLevel(10, 20)).toBe(3);
        expect(heatmapIntensityLevel(15, 20)).toBe(4);
        expect(heatmapIntensityLevel(20, 20)).toBe(4);
    });

    it('pads heatmap weeks to Sunday–Saturday columns and marks month transitions', () => {
        // 2026-12-09 is a Wednesday (day 3) -> 3 leading padding cells
        const points = [
            { date: '2026-12-09', count: 2 },
            { date: '2026-12-10', count: 0 },
            { date: '2026-12-11', count: 8 },
            { date: '2026-12-12', count: 4 },
            { date: '2026-12-13', count: 1 },
        ];

        const weeks = buildHeatmapWeeks(points);
        expect(weeks).toHaveLength(2);
        expect(weeks[0].monthLabel).toBe('Dec');
        expect(weeks[0].cells.slice(0, 3).every((cell) => cell.isPadding)).toBe(true);
        expect(weeks[0].cells[3]).toMatchObject({ date: '2026-12-09', count: 2, isPadding: false });
        expect(weeks[0].cells[5]).toMatchObject({ date: '2026-12-11', count: 8, level: 4 });
        expect(weeks[1].cells[0]).toMatchObject({ date: '2026-12-13', count: 1, level: 1 });
        expect(weeks[1].cells[1].isPadding).toBe(true);
    });

    it('computes SVG trend coordinates bounded within chart padding', () => {
        const single = buildTrendPolylinePoints([75], 400, 160, 16);
        expect(single).toEqual([{ x: 200, y: 48, score: 75 }]);

        const multi = buildTrendPolylinePoints([0, 50, 100], 400, 160, 16);
        expect(multi[0]).toEqual({ x: 16, y: 144, score: 0 });
        expect(multi[1]).toEqual({ x: 200, y: 80, score: 50 });
        expect(multi[2]).toEqual({ x: 384, y: 16, score: 100 });
    });
});
