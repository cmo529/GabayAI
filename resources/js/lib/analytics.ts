import type { DailyActivityPoint } from '@/types/gabay';

export interface HeatmapCell {
    date: string;
    count: number;
    level: 0 | 1 | 2 | 3 | 4;
    isPadding: boolean;
}

export interface HeatmapWeek {
    weekIndex: number;
    monthLabel: string | null;
    cells: HeatmapCell[];
}

export interface TrendCoordinate {
    x: number;
    y: number;
    score: number;
}

const MONTH_SHORT = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'] as const;

export function heatmapIntensityLevel(count: number, maxCount: number): 0 | 1 | 2 | 3 | 4 {
    if (count <= 0 || maxCount <= 0) {
        return 0;
    }
    const ratio = count / maxCount;
    if (ratio >= 0.75) return 4;
    if (ratio >= 0.5) return 3;
    if (ratio >= 0.25) return 2;
    return 1;
}

export function buildHeatmapWeeks(points: DailyActivityPoint[]): HeatmapWeek[] {
    if (points.length === 0) {
        return [];
    }

    const maxCount = points.reduce((max, pt) => (pt.count > max ? pt.count : max), 0);
    const firstDate = parseIsoDateUtc(points[0].date);
    const startWeekday = firstDate ? firstDate.getUTCDay() : 0;

    const paddedCells: HeatmapCell[] = [];
    for (let i = 0; i < startWeekday; i += 1) {
        paddedCells.push({
            date: '',
            count: 0,
            level: 0,
            isPadding: true,
        });
    }

    for (const point of points) {
        paddedCells.push({
            date: point.date,
            count: point.count,
            level: heatmapIntensityLevel(point.count, maxCount),
            isPadding: false,
        });
    }

    while (paddedCells.length % 7 !== 0) {
        paddedCells.push({
            date: '',
            count: 0,
            level: 0,
            isPadding: true,
        });
    }

    const weeks: HeatmapWeek[] = [];
    let lastMonthKey = '';

    for (let w = 0; w < paddedCells.length / 7; w += 1) {
        const slice = paddedCells.slice(w * 7, w * 7 + 7);
        const firstReal = slice.find((cell) => !cell.isPadding && cell.date.length >= 7);
        let monthLabel: string | null = null;
        if (firstReal) {
            const monthKey = firstReal.date.slice(0, 7);
            if (monthKey !== lastMonthKey) {
                const parsed = parseIsoDateUtc(firstReal.date);
                if (parsed) {
                    monthLabel = MONTH_SHORT[parsed.getUTCMonth()];
                }
                lastMonthKey = monthKey;
            }
        }
        weeks.push({
            weekIndex: w,
            monthLabel,
            cells: slice,
        });
    }

    return weeks;
}

export function buildTrendPolylinePoints(
    scores: number[],
    width: number,
    height: number,
    padding: number,
): TrendCoordinate[] {
    if (scores.length === 0) {
        return [];
    }

    const usableWidth = Math.max(1, width - padding * 2);
    const usableHeight = Math.max(1, height - padding * 2);

    return scores.map((rawScore, index) => {
        const clamped = Math.max(0, Math.min(100, rawScore));
        const x =
            scores.length === 1 ? padding + usableWidth / 2 : padding + (index / (scores.length - 1)) * usableWidth;
        const y = padding + ((100 - clamped) / 100) * usableHeight;
        return {
            x: Math.round(x * 10) / 10,
            y: Math.round(y * 10) / 10,
            score: clamped,
        };
    });
}

function parseIsoDateUtc(iso: string): Date | null {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
    if (!match) return null;
    const year = Number(match[1]);
    const month = Number(match[2]) - 1;
    const day = Number(match[3]);
    const date = new Date(Date.UTC(year, month, day));
    return Number.isNaN(date.getTime()) ? null : date;
}
