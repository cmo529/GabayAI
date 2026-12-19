import { createAnimatedIcon } from './createAnimatedIcon';

export type { AnimatedIconComponent, AnimatedIconHandle, AnimatedIconProps } from './createAnimatedIcon';

export const AlertCircle = createAnimatedIcon('AlertCircle', 'la-alert-circle', [
    { tag: 'circle', attrs: { cx: '12', cy: '12', r: '10', key: '1mglay' } },
    {
        tag: 'g',
        attrs: { class: 'la-mark' },
        children: [
            { tag: 'line', attrs: { x1: '12', x2: '12', y1: '8', y2: '12', key: '1pkeuh' } },
            { tag: 'line', attrs: { x1: '12', x2: '12.01', y1: '16', y2: '16', key: '4dfq90' } },
        ],
    },
]);

export const AlertTriangle = createAnimatedIcon('AlertTriangle', 'la-alert-circle', [
    {
        tag: 'path',
        attrs: {
            d: 'm21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3',
            key: 'c3ski4',
        },
    },
    {
        tag: 'g',
        attrs: { class: 'la-mark' },
        children: [
            { tag: 'path', attrs: { d: 'M12 9v4', key: 'juzpu7' } },
            { tag: 'path', attrs: { d: 'M12 17h.01', key: 'p32p05' } },
        ],
    },
]);

export const Archive = createAnimatedIcon('Archive', 'la-part', [
    { tag: 'rect', attrs: { width: '20', height: '5', x: '2', y: '3', rx: '1', key: 'arch-1' } },
    { tag: 'path', attrs: { d: 'M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8', key: 'arch-2' } },
    { tag: 'path', attrs: { d: 'M10 12h4', key: 'arch-3' } },
]);

export const ArchiveRestore = createAnimatedIcon('ArchiveRestore', 'la-part', [
    { tag: 'rect', attrs: { width: '20', height: '5', x: '2', y: '3', rx: '1', key: 'archr-1' } },
    { tag: 'path', attrs: { d: 'M4 8v11a2 2 0 0 0 2 2h2', key: 'archr-2' } },
    { tag: 'path', attrs: { d: 'M20 8v11a2 2 0 0 1-2 2h-2', key: 'archr-3' } },
    { tag: 'path', attrs: { d: 'm9 15 3-3 3 3', key: 'archr-4' } },
    { tag: 'path', attrs: { d: 'M12 12v9', key: 'archr-5' } },
]);

export const ArrowLeft = createAnimatedIcon('ArrowLeft', 'la-arrow-left', [
    {
        tag: 'g',
        attrs: { class: 'la-arrow' },
        children: [
            { tag: 'path', attrs: { d: 'm12 19-7-7 7-7', key: '1l729n' } },
            { tag: 'path', attrs: { d: 'M19 12H5', key: 'x3x0zl' } },
        ],
    },
]);

export const ArrowLeftRight = createAnimatedIcon('ArrowLeftRight', 'la-part', [
    { tag: 'path', attrs: { d: 'M8 3 4 7l4 4', key: 'alr-1' } },
    { tag: 'path', attrs: { d: 'M4 7h16', key: 'alr-2' } },
    { tag: 'path', attrs: { d: 'm16 21 4-4-4-4', key: 'alr-3' } },
    { tag: 'path', attrs: { d: 'M20 17H4', key: 'alr-4' } },
]);

export const ArrowRight = createAnimatedIcon('ArrowRight', 'la-arrow-right', [
    {
        tag: 'g',
        attrs: { class: 'la-arrow' },
        children: [
            { tag: 'path', attrs: { d: 'M5 12h14', key: '1ays0h' } },
            { tag: 'path', attrs: { d: 'm12 5 7 7-7 7', key: 'xquz4c' } },
        ],
    },
]);

export const BarChart3 = createAnimatedIcon('BarChart3', 'la-part', [
    { tag: 'path', attrs: { d: 'M3 3v18h18', key: 'bc-1' } },
    { tag: 'path', attrs: { d: 'M18 17V9', key: 'bc-2' } },
    { tag: 'path', attrs: { d: 'M13 17V5', key: 'bc-3' } },
    { tag: 'path', attrs: { d: 'M8 17v-3', key: 'bc-4' } },
]);

export const Bookmark = createAnimatedIcon('Bookmark', 'la-part', [
    { tag: 'path', attrs: { d: 'm19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z', key: 'bm-1' } },
]);

export const BookOpen = createAnimatedIcon('BookOpen', 'la-book-open', [
    {
        tag: 'g',
        attrs: { class: 'la-pages' },
        children: [
            { tag: 'path', attrs: { d: 'M12 5v16', key: '1f6ucr' } },
            {
                tag: 'path',
                attrs: {
                    d: 'M20.001 19A2 2 0 0 0 22 17V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2 5 5 0 0 1 4-2z',
                    key: '1hjely',
                },
            },
        ],
    },
]);

export const Camera = createAnimatedIcon('Camera', 'la-camera', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            {
                tag: 'path',
                attrs: {
                    d: 'M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z',
                    key: '10k9p1',
                },
            },
            { tag: 'circle', attrs: { cx: '12', cy: '13', r: '3', key: '1s0b0q' } },
        ],
    },
]);

export const Check = createAnimatedIcon('Check', 'la-check', [
    { tag: 'path', attrs: { class: 'la-stroke', d: 'M20 6 9 17l-5-5', pathLength: 1, key: '1gmf2c' } },
]);

export const CheckCircle2 = createAnimatedIcon('CheckCircle2', 'la-check-circle', [
    { tag: 'circle', attrs: { class: 'la-circle', cx: '12', cy: '12', r: '10', key: '1mglay' } },
    { tag: 'path', attrs: { class: 'la-stroke', d: 'm16 9-5.5 5.5L8 12', pathLength: 1, key: 'xofnsj' } },
]);

export const ChevronDown = createAnimatedIcon('ChevronDown', 'la-chevron-down', [
    { tag: 'path', attrs: { class: 'la-part', d: 'm6 9 6 6 6-6', key: 'qrunsl' } },
]);

export const ChevronLeft = createAnimatedIcon('ChevronLeft', 'la-chevron-left', [
    { tag: 'path', attrs: { class: 'la-part', d: 'm15 18-6-6 6-6', key: '1wnfg3' } },
]);

export const ChevronRight = createAnimatedIcon('ChevronRight', 'la-chevron-right', [
    { tag: 'path', attrs: { class: 'la-part', d: 'm9 18 6-6-6-6', key: 'mthhwq' } },
]);

export const ChevronUp = createAnimatedIcon('ChevronUp', 'la-chevron-up', [
    { tag: 'path', attrs: { class: 'la-part', d: 'm18 15-6-6-6 6', key: '153udz' } },
]);

export const ChevronsUpDown = createAnimatedIcon('ChevronsUpDown', 'la-chevrons-up-down', [
    { tag: 'path', attrs: { class: 'la-part', d: 'm7 15 5 5 5-5', key: '192g8n' } },
    { tag: 'path', attrs: { class: 'la-part', d: 'm7 9 5-5 5 5', key: '1s5f9e' } },
]);

export const Circle = createAnimatedIcon('Circle', 'la-circle', [
    { tag: 'circle', attrs: { class: 'la-part', cx: '12', cy: '12', r: '10', key: '1mglay' } },
]);

export const Clock = createAnimatedIcon('Clock', 'la-clock', [
    { tag: 'circle', attrs: { cx: '12', cy: '12', r: '10', key: '1mglay' } },
    { tag: 'path', attrs: { class: 'la-minute-hand', d: 'M12 6v6', key: 'clock-min' } },
    { tag: 'path', attrs: { class: 'la-hour-hand', d: 'M12 12l4 2', key: 'clock-hr' } },
]);

export const Cloud = createAnimatedIcon('Cloud', 'la-cloud', [
    {
        tag: 'path',
        attrs: { class: 'la-part', d: 'M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9', key: '1dankx' },
    },
]);

export const Copy = createAnimatedIcon('Copy', 'la-copy', [
    { tag: 'rect', attrs: { width: '14', height: '14', x: '8', y: '8', rx: '2', ry: '2', key: 'copy-rect' } },
    {
        tag: 'path',
        attrs: {
            class: 'la-part',
            d: 'M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2',
            key: 'copy-back',
        },
    },
]);

export const Download = createAnimatedIcon('Download', 'la-download', [
    {
        tag: 'g',
        attrs: { class: 'la-arrow' },
        children: [
            { tag: 'path', attrs: { d: 'M12 15V3', key: 'm9g1x1' } },
            { tag: 'path', attrs: { d: 'm7 10 5 5 5-5', key: 'brsn70' } },
        ],
    },
    { tag: 'path', attrs: { d: 'M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4', key: 'ih7n3h' } },
]);

export const Ellipsis = createAnimatedIcon('Ellipsis', 'la-ellipsis', [
    { tag: 'circle', attrs: { class: 'la-dot-1', cx: '5', cy: '12', r: '1', key: '1pcz8c' } },
    { tag: 'circle', attrs: { class: 'la-dot-2', cx: '12', cy: '12', r: '1', key: '41hilf' } },
    { tag: 'circle', attrs: { class: 'la-dot-3', cx: '19', cy: '12', r: '1', key: '1wjl8i' } },
]);

export const Eye = createAnimatedIcon('Eye', 'la-eye', [
    {
        tag: 'path',
        attrs: {
            class: 'la-eye-outer',
            d: 'M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0',
            key: '1nclc0',
        },
    },
    { tag: 'circle', attrs: { class: 'la-pupil', cx: '12', cy: '12', r: '3', key: '1v7zrd' } },
]);

export const EyeOff = createAnimatedIcon('EyeOff', 'la-eye-off', [
    {
        tag: 'path',
        attrs: {
            d: 'M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.8 10.8 0 0 1-1.444 2.49',
            key: 'sschsj',
        },
    },
    { tag: 'path', attrs: { d: 'M14.084 14.158a3 3 0 0 1-4.242-4.242', key: '151rxh' } },
    {
        tag: 'path',
        attrs: {
            d: 'M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143',
            key: '13bj9a',
        },
    },
    { tag: 'path', attrs: { class: 'la-slash', d: 'm2 2 20 20', pathLength: 1, key: '1ooewy' } },
]);

export const FileJson = createAnimatedIcon('FileJson', 'la-file-json', [
    {
        tag: 'path',
        attrs: {
            d: 'M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z',
            key: '1oefj6',
        },
    },
    { tag: 'path', attrs: { d: 'M14 2v5a1 1 0 0 0 1 1h5', key: 'wfsgrz' } },
    {
        tag: 'path',
        attrs: {
            class: 'la-brace-left',
            d: 'M10 12a1 1 0 0 0-1 1v1a1 1 0 0 1-1 1 1 1 0 0 1 1 1v1a1 1 0 0 0 1 1',
            key: '1oajmo',
        },
    },
    {
        tag: 'path',
        attrs: {
            class: 'la-brace-right',
            d: 'M14 18a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1 1 1 0 0 1-1-1v-1a1 1 0 0 0-1-1',
            key: 'mpwhp6',
        },
    },
]);

export const FileText = createAnimatedIcon('FileText', 'la-file-text', [
    {
        tag: 'path',
        attrs: {
            d: 'M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z',
            key: '1oefj6',
        },
    },
    { tag: 'path', attrs: { d: 'M14 2v5a1 1 0 0 0 1 1h5', key: 'wfsgrz' } },
    { tag: 'path', attrs: { class: 'la-line-1', d: 'M10 9H8', pathLength: 1, key: 'b1mrlr' } },
    { tag: 'path', attrs: { class: 'la-line-2', d: 'M16 13H8', pathLength: 1, key: 't4e002' } },
    { tag: 'path', attrs: { class: 'la-line-3', d: 'M16 17H8', pathLength: 1, key: 'z1uh3a' } },
]);

export const FileUp = createAnimatedIcon('FileUp', 'la-file-up', [
    {
        tag: 'path',
        attrs: {
            d: 'M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z',
            key: '1oefj6',
        },
    },
    { tag: 'path', attrs: { d: 'M14 2v5a1 1 0 0 0 1 1h5', key: 'wfsgrz' } },
    {
        tag: 'g',
        attrs: { class: 'la-arrow' },
        children: [
            { tag: 'path', attrs: { d: 'M12 12v6', key: '3ahymv' } },
            { tag: 'path', attrs: { d: 'm15 15-3-3-3 3', key: '15xj92' } },
        ],
    },
]);

export const Flame = createAnimatedIcon('Flame', 'la-part', [
    {
        tag: 'path',
        attrs: {
            d: 'M8.5 14.5A2.5 2.5 0 0 0 11 12c0-1.38-.5-2-1-3-1.072-2.143-.224-4.054 2-6 .5 2.5 2 4.9 4 6.5 2 1.6 3 3.5 3 5.5a7 7 0 1 1-14 0c0-1.153.433-2.294 1-3a2.5 2.5 0 0 0 2.5 2.5z',
            key: 'flm-1',
        },
    },
]);

export const Folder = createAnimatedIcon('Folder', 'la-folder', [
    {
        tag: 'path',
        attrs: {
            class: 'la-part',
            d: 'M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z',
            key: '10t7t0',
        },
    },
]);

export const Globe = createAnimatedIcon('Globe', 'la-globe', [
    { tag: 'circle', attrs: { cx: '12', cy: '12', r: '10', key: 'globe-outer' } },
    {
        tag: 'path',
        attrs: { class: 'la-part', d: 'M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20', key: 'globe-meridian' },
    },
    { tag: 'path', attrs: { d: 'M2 12h20', key: 'globe-equator' } },
]);

export const Heart = createAnimatedIcon('Heart', 'la-part', [
    {
        tag: 'path',
        attrs: {
            class: 'la-part',
            d: 'M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z',
            key: 'hrt-1',
        },
    },
]);

export const HelpCircle = createAnimatedIcon('HelpCircle', 'la-help-circle', [
    { tag: 'circle', attrs: { cx: '12', cy: '12', r: '10', key: '1mglay' } },
    {
        tag: 'g',
        attrs: { class: 'la-qmark' },
        children: [
            { tag: 'path', attrs: { d: 'M9 9.5a3 2.5 0 0 1 6 0c0 2-2 2-3 3.5', key: '1k8m61' } },
            { tag: 'path', attrs: { d: 'M12 17h.01', key: 'p32p05' } },
        ],
    },
]);

export const History = createAnimatedIcon('History', 'la-history', [
    {
        tag: 'g',
        attrs: { class: 'la-arc' },
        children: [
            { tag: 'path', attrs: { d: 'M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8', key: '1357e3' } },
            { tag: 'path', attrs: { d: 'M3 3v5h5', key: '1xhq8a' } },
        ],
    },
    { tag: 'path', attrs: { class: 'la-hand', d: 'M12 7v5l4 2', key: '1fdv2h' } },
]);

export const Images = createAnimatedIcon('Images', 'la-images', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            { tag: 'path', attrs: { d: 'M18 22H4a2 2 0 0 1-2-2V6', key: '15w9a0' } },
            { tag: 'path', attrs: { d: 'm22 13-1.296-1.296a2.41 2.41 0 0 0-3.408 0L11 18', key: '1v2y1b' } },
            { tag: 'circle', attrs: { cx: '12', cy: '8', r: '2', key: '1a3x8d' } },
            { tag: 'rect', attrs: { width: '16', height: '16', x: '6', y: '2', rx: '2', key: '1c7k2z' } },
        ],
    },
]);

export const KeyRound = createAnimatedIcon('KeyRound', 'la-key-round', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            {
                tag: 'path',
                attrs: {
                    d: 'M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z',
                    key: '1s6t7t',
                },
            },
            { tag: 'circle', attrs: { cx: '16.5', cy: '7.5', r: '.5', fill: 'currentColor', key: 'w0ekpg' } },
        ],
    },
]);

export const Layers = createAnimatedIcon('Layers', 'la-layers', [
    {
        tag: 'path',
        attrs: {
            class: 'la-layer-top',
            d: 'M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z',
            key: 'zw3jo',
        },
    },
    {
        tag: 'path',
        attrs: { d: 'M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12', key: '1wduqc' },
    },
    {
        tag: 'path',
        attrs: {
            class: 'la-layer-bottom',
            d: 'M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17',
            key: 'kqbvx6',
        },
    },
]);

export const LayoutGrid = createAnimatedIcon('LayoutGrid', 'la-layout-grid', [
    { tag: 'rect', attrs: { width: '7', height: '7', x: '3', y: '3', rx: '1', key: '1g98yp' } },
    { tag: 'rect', attrs: { width: '7', height: '7', x: '14', y: '3', rx: '1', key: '6d4x9k' } },
    { tag: 'rect', attrs: { width: '7', height: '7', x: '14', y: '14', rx: '1', key: '1q3v2n' } },
    { tag: 'rect', attrs: { width: '7', height: '7', x: '3', y: '14', rx: '1', key: '1r8m2c' } },
]);

export const Link2 = createAnimatedIcon('Link2', 'la-part', [
    { tag: 'path', attrs: { d: 'M9 17H7A5 5 0 0 1 7 7h2', key: 'l2-1' } },
    { tag: 'path', attrs: { d: 'M15 7h2a5 5 0 1 1 0 10h-2', key: 'l2-2' } },
    { tag: 'line', attrs: { x1: '8', x2: '16', y1: '12', y2: '12', key: 'l2-3' } },
]);

export const Merge = createAnimatedIcon('Merge', 'la-part', [
    { tag: 'path', attrs: { d: 'm8 6 4-4 4 4', key: 'mrg-1' } },
    { tag: 'path', attrs: { d: 'M12 2v10.3a4 4 0 0 1-1.172 2.872L4 22', key: 'mrg-2' } },
    { tag: 'path', attrs: { d: 'm20 22-5-5', key: 'mrg-3' } },
]);

export const Loader2 = createAnimatedIcon('Loader2', 'la-loader', [
    { tag: 'path', attrs: { class: 'la-part', d: 'M21 12a9 9 0 1 1-6.219-8.56', key: '13zald' } },
]);

export const Lock = createAnimatedIcon('Lock', 'la-lock', [
    { tag: 'rect', attrs: { width: '18', height: '11', x: '3', y: '11', rx: '2', ry: '2', key: 'lock-body' } },
    { tag: 'path', attrs: { class: 'la-part', d: 'M7 11V7a5 5 0 0 1 10 0v4', key: 'lock-shackle' } },
]);

export const LogIn = createAnimatedIcon('LogIn', 'la-arrow-right', [
    { tag: 'path', attrs: { d: 'M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4', key: 'login-door' } },
    {
        tag: 'g',
        attrs: { class: 'la-arrow' },
        children: [
            { tag: 'path', attrs: { d: 'm10 17 5-5-5-5', key: 'login-tip' } },
            { tag: 'line', attrs: { x1: '15', x2: '3', y1: '12', y2: '12', key: 'login-line' } },
        ],
    },
]);

export const LogOut = createAnimatedIcon('LogOut', 'la-arrow-right', [
    { tag: 'path', attrs: { d: 'M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4', key: 'logout-door' } },
    {
        tag: 'g',
        attrs: { class: 'la-arrow' },
        children: [
            { tag: 'path', attrs: { d: 'm16 17 5-5-5-5', key: 'logout-tip' } },
            { tag: 'path', attrs: { d: 'M21 12H9', key: 'logout-line' } },
        ],
    },
]);

export const Mail = createAnimatedIcon('Mail', 'la-mail', [
    { tag: 'rect', attrs: { width: '20', height: '16', x: '2', y: '4', rx: '2', key: 'mail-rect' } },
    { tag: 'path', attrs: { class: 'la-part', d: 'm22 7-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7', key: 'mail-flap' } },
]);

export const Monitor = createAnimatedIcon('Monitor', 'la-monitor', [
    { tag: 'rect', attrs: { width: '20', height: '14', x: '2', y: '3', rx: '2', key: '48i651' } },
    { tag: 'line', attrs: { x1: '8', x2: '16', y1: '21', y2: '21', key: '1svkeh' } },
    { tag: 'line', attrs: { x1: '12', x2: '12', y1: '17', y2: '21', key: 'bb3vq' } },
]);

export const Moon = createAnimatedIcon('Moon', 'la-moon', [
    {
        tag: 'path',
        attrs: {
            class: 'la-part',
            d: 'M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401',
            key: 'kfwtm',
        },
    },
]);

export const Palette = createAnimatedIcon('Palette', 'la-palette', [
    {
        tag: 'path',
        attrs: {
            class: 'la-part',
            d: 'M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z',
            key: 'e79jfc',
        },
    },
    { tag: 'circle', attrs: { cx: '13.5', cy: '6.5', r: '.5', fill: 'currentColor', key: '18w7p1' } },
    { tag: 'circle', attrs: { cx: '17.5', cy: '10.5', r: '.5', fill: 'currentColor', key: '18w7p2' } },
    { tag: 'circle', attrs: { cx: '6.5', cy: '12.5', r: '.5', fill: 'currentColor', key: '18w7p3' } },
    { tag: 'circle', attrs: { cx: '8.5', cy: '7.5', r: '.5', fill: 'currentColor', key: '18w7p4' } },
]);

export const Pencil = createAnimatedIcon('Pencil', 'la-pencil', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            {
                tag: 'path',
                attrs: {
                    d: 'M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z',
                    key: '1a8usu',
                },
            },
            { tag: 'path', attrs: { d: 'm15 5 4 4', key: '1mk7zo' } },
        ],
    },
]);

export const Plus = createAnimatedIcon('Plus', 'la-plus', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            { tag: 'path', attrs: { d: 'M5 12h14', key: '1ays0h' } },
            { tag: 'path', attrs: { d: 'M12 5v14', key: 's699le' } },
        ],
    },
]);

export const RefreshCw = createAnimatedIcon('RefreshCw', 'la-refresh-cw', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            { tag: 'path', attrs: { d: 'M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8', key: 'v9h5vc' } },
            { tag: 'path', attrs: { d: 'M21 3v5h-5', key: '1q7to0' } },
            { tag: 'path', attrs: { d: 'M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16', key: '3uifl3' } },
            { tag: 'path', attrs: { d: 'M8 16H3v5', key: '1cv678' } },
        ],
    },
]);

export const RotateCcw = createAnimatedIcon('RotateCcw', 'la-rotate-ccw', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            { tag: 'path', attrs: { d: 'M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8', key: '1357e3' } },
            { tag: 'path', attrs: { d: 'M3 3v5h5', key: '1xhq8a' } },
        ],
    },
]);

export const RotateCw = createAnimatedIcon('RotateCw', 'la-rotate-cw', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            { tag: 'path', attrs: { d: 'M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8', key: '1p45f6' } },
            { tag: 'path', attrs: { d: 'M21 3v5h-5', key: '1q7to0' } },
        ],
    },
]);

export const Search = createAnimatedIcon('Search', 'la-search', [
    { tag: 'circle', attrs: { cx: '11', cy: '11', r: '8', key: '4ej97u' } },
    { tag: 'path', attrs: { class: 'la-part', d: 'm21 21-4.3-4.3', key: '1qie3q' } },
]);

export const Server = createAnimatedIcon('Server', 'la-server', [
    { tag: 'rect', attrs: { width: '20', height: '8', x: '2', y: '2', rx: '2', ry: '2', key: 'ngkwjq' } },
    { tag: 'rect', attrs: { width: '20', height: '8', x: '2', y: '14', rx: '2', ry: '2', key: 'iecqi9' } },
    { tag: 'line', attrs: { class: 'la-led-1', x1: '6', x2: '6.01', y1: '6', y2: '6', key: '16zg32' } },
    { tag: 'line', attrs: { class: 'la-led-2', x1: '6', x2: '6.01', y1: '18', y2: '18', key: 'nzw8ys' } },
]);

export const Settings = createAnimatedIcon('Settings', 'la-settings', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            {
                tag: 'path',
                attrs: {
                    d: 'M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915',
                    key: '1i5ecw',
                },
            },
            { tag: 'circle', attrs: { cx: '12', cy: '12', r: '3', key: '1v7zrd' } },
        ],
    },
]);

export const Share2 = createAnimatedIcon('Share2', 'la-part', [
    { tag: 'circle', attrs: { cx: '18', cy: '5', r: '3', key: 'sh2-1' } },
    { tag: 'circle', attrs: { cx: '6', cy: '12', r: '3', key: 'sh2-2' } },
    { tag: 'circle', attrs: { cx: '18', cy: '19', r: '3', key: 'sh2-3' } },
    { tag: 'line', attrs: { x1: '8.59', x2: '15.42', y1: '13.51', y2: '17.49', key: 'sh2-4' } },
    { tag: 'line', attrs: { x1: '15.41', x2: '8.59', y1: '6.51', y2: '10.49', key: 'sh2-5' } },
]);

export const Star = createAnimatedIcon('Star', 'la-part', [
    {
        tag: 'path',
        attrs: {
            d: 'M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z',
            key: 'star-1',
        },
    },
]);

export const Shield = createAnimatedIcon('Shield', 'la-shield', [
    {
        tag: 'path',
        attrs: {
            class: 'la-part',
            d: 'M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z',
            key: 'shield-path',
        },
    },
]);

export const Shuffle = createAnimatedIcon('Shuffle', 'la-part', [
    { tag: 'path', attrs: { d: 'm18 14 4 4-4 4', key: 'shuf-1' } },
    { tag: 'path', attrs: { d: 'm18 2 4 4-4 4', key: 'shuf-2' } },
    { tag: 'path', attrs: { d: 'M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22', key: 'shuf-3' } },
    { tag: 'path', attrs: { d: 'M2 6h1.972a4 4 0 0 1 3.6 2.2', key: 'shuf-4' } },
    { tag: 'path', attrs: { d: 'M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45', key: 'shuf-5' } },
]);

export const Skull = createAnimatedIcon('Skull', 'la-part', [
    { tag: 'path', attrs: { d: 'm12.5 17-.5-1-.5 1h1z', key: 'skl-1' } },
    {
        tag: 'path',
        attrs: {
            d: 'M15 22a1 1 0 0 0 1-1v-1a2 2 0 0 0 1.56-3.25 8 8 0 1 0-11.12 0A2 2 0 0 0 8 20v1a1 1 0 0 0 1 1z',
            key: 'skl-2',
        },
    },
    { tag: 'circle', attrs: { cx: '15', cy: '12', r: '1', key: 'skl-3' } },
    { tag: 'circle', attrs: { cx: '9', cy: '12', r: '1', key: 'skl-4' } },
]);

export const SlidersHorizontal = createAnimatedIcon('SlidersHorizontal', 'la-part', [
    { tag: 'line', attrs: { x1: '21', x2: '14', y1: '4', y2: '4', key: 'sh-1' } },
    { tag: 'line', attrs: { x1: '10', x2: '3', y1: '4', y2: '4', key: 'sh-2' } },
    { tag: 'line', attrs: { x1: '21', x2: '12', y1: '12', y2: '12', key: 'sh-3' } },
    { tag: 'line', attrs: { x1: '8', x2: '3', y1: '12', y2: '12', key: 'sh-4' } },
    { tag: 'line', attrs: { x1: '21', x2: '16', y1: '20', y2: '20', key: 'sh-5' } },
    { tag: 'line', attrs: { x1: '12', x2: '3', y1: '20', y2: '20', key: 'sh-6' } },
    { tag: 'line', attrs: { x1: '14', x2: '14', y1: '2', y2: '6', key: 'sh-7' } },
    { tag: 'line', attrs: { x1: '8', x2: '8', y1: '10', y2: '14', key: 'sh-8' } },
    { tag: 'line', attrs: { x1: '16', x2: '16', y1: '18', y2: '22', key: 'sh-9' } },
]);

export const Sparkles = createAnimatedIcon('Sparkles', 'la-sparkles', [
    {
        tag: 'path',
        attrs: {
            class: 'la-sparkle-main',
            d: 'M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z',
            key: '1s2grr',
        },
    },
    {
        tag: 'g',
        attrs: { class: 'la-sparkle-sm' },
        children: [
            { tag: 'path', attrs: { d: 'M20 2v4', key: '1rf3ol' } },
            { tag: 'path', attrs: { d: 'M22 4h-4', key: 'gwowj6' } },
        ],
    },
    { tag: 'circle', attrs: { class: 'la-sparkle-dot', cx: '4', cy: '20', r: '2', key: '6kqj1y' } },
]);

export const Sun = createAnimatedIcon('Sun', 'la-sun', [
    { tag: 'circle', attrs: { class: 'la-core', cx: '12', cy: '12', r: '4', key: '4exip2' } },
    { tag: 'path', attrs: { class: 'la-ray la-ray-1', d: 'M12 2v2', key: 'tus03m' } },
    { tag: 'path', attrs: { class: 'la-ray la-ray-2', d: 'm19.07 4.93-1.41 1.41', key: '1shlcs' } },
    { tag: 'path', attrs: { class: 'la-ray la-ray-3', d: 'M20 12h2', key: '1q8mjw' } },
    { tag: 'path', attrs: { class: 'la-ray la-ray-4', d: 'm17.66 17.66 1.41 1.41', key: 'ptbguv' } },
    { tag: 'path', attrs: { class: 'la-ray la-ray-5', d: 'M12 20v2', key: '1lh1kg' } },
    { tag: 'path', attrs: { class: 'la-ray la-ray-6', d: 'm6.34 17.66-1.41 1.41', key: '1m8zz5' } },
    { tag: 'path', attrs: { class: 'la-ray la-ray-7', d: 'M2 12h2', key: '1t8f8n' } },
    { tag: 'path', attrs: { class: 'la-ray la-ray-8', d: 'm4.93 4.93 1.41 1.41', key: '149t6j' } },
]);

export const Swords = createAnimatedIcon('Swords', 'la-part', [
    { tag: 'path', attrs: { d: 'M14.5 17.5 3 6V3h3l11.5 11.5', key: 'swd-1' } },
    { tag: 'path', attrs: { d: 'M13 19l6-6', key: 'swd-2' } },
    { tag: 'path', attrs: { d: 'M16 16l4 4', key: 'swd-3' } },
    { tag: 'path', attrs: { d: 'M19 21l2-2', key: 'swd-4' } },
    { tag: 'path', attrs: { d: 'M14.5 6.5 18 3h3v3l-3.5 3.5', key: 'swd-5' } },
    { tag: 'path', attrs: { d: 'M5 14l4 4', key: 'swd-6' } },
    { tag: 'path', attrs: { d: 'M7 17l-3 3', key: 'swd-7' } },
    { tag: 'path', attrs: { d: 'M3 19l2 2', key: 'swd-8' } },
]);

export const Tag = createAnimatedIcon('Tag', 'la-tag', [
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            {
                tag: 'path',
                attrs: {
                    d: 'M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z',
                    key: '1a3d8f',
                },
            },
            { tag: 'circle', attrs: { cx: '7.5', cy: '7.5', r: '.5', fill: 'currentColor', key: '10k9t4' } },
        ],
    },
]);

export const Timer = createAnimatedIcon('Timer', 'la-part', [
    { tag: 'line', attrs: { x1: '10', x2: '14', y1: '2', y2: '2', key: 'tm-1' } },
    { tag: 'line', attrs: { x1: '12', x2: '15', y1: '14', y2: '11', key: 'tm-2' } },
    { tag: 'circle', attrs: { cx: '12', cy: '14', r: '8', key: 'tm-3' } },
]);

export const Trash2 = createAnimatedIcon('Trash2', 'la-trash', [
    {
        tag: 'g',
        attrs: { class: 'la-bin' },
        children: [
            { tag: 'path', attrs: { d: 'M10 11v6', key: 'nco0om' } },
            { tag: 'path', attrs: { d: 'M14 11v6', key: 'outv1u' } },
            { tag: 'path', attrs: { d: 'M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6', key: 'miytrc' } },
        ],
    },
    {
        tag: 'g',
        attrs: { class: 'la-lid' },
        children: [
            { tag: 'path', attrs: { d: 'M3 6h18', key: 'd0wm0j' } },
            { tag: 'path', attrs: { d: 'M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2', key: 'e791ji' } },
        ],
    },
]);

export const TrendingUp = createAnimatedIcon('TrendingUp', 'la-part', [
    { tag: 'path', attrs: { d: 'm22 7-8.5 8.5-5-5L2 17', key: 'tup-1' } },
    { tag: 'path', attrs: { d: 'M16 7h6v6', key: 'tup-2' } },
]);

export const Trophy = createAnimatedIcon('Trophy', 'la-part', [
    { tag: 'path', attrs: { d: 'M6 9H4.5a2.5 2.5 0 0 1 0-5H6', key: 'trp-1' } },
    { tag: 'path', attrs: { d: 'M18 9h1.5a2.5 2.5 0 0 0 0-5H18', key: 'trp-2' } },
    { tag: 'path', attrs: { d: 'M4 22h16', key: 'trp-3' } },
    { tag: 'path', attrs: { d: 'M10 14.66V17c0 .55-.47.98-.97 1.21C7.85 18.75 7 20.24 7 22', key: 'trp-4' } },
    { tag: 'path', attrs: { d: 'M14 14.66V17c0 .55.47.98.97 1.21C16.15 18.75 17 20.24 17 22', key: 'trp-5' } },
    { tag: 'path', attrs: { d: 'M18 2H6v7a6 6 0 0 0 12 0V2Z', key: 'trp-6' } },
]);

export const Undo2 = createAnimatedIcon('Undo2', 'la-rotate-ccw', [
    { tag: 'path', attrs: { d: 'M9 14 4 9l5-5', key: 'u2-1' } },
    { tag: 'path', attrs: { d: 'M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11', key: 'u2-2' } },
]);

export const Upload = createAnimatedIcon('Upload', 'la-upload', [
    {
        tag: 'g',
        attrs: { class: 'la-arrow' },
        children: [
            { tag: 'path', attrs: { d: 'M12 3v12', key: '1x0j5s' } },
            { tag: 'path', attrs: { d: 'm17 8-5-5-5 5', key: '7q97r8' } },
        ],
    },
    { tag: 'path', attrs: { d: 'M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4', key: 'ih7n3h' } },
]);

export const User = createAnimatedIcon('User', 'la-user', [
    { tag: 'path', attrs: { class: 'la-part', d: 'M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2', key: 'user-body' } },
    { tag: 'circle', attrs: { cx: '12', cy: '7', r: '4', key: 'user-head' } },
]);

export const UserPlus = createAnimatedIcon('UserPlus', 'la-user-plus', [
    { tag: 'path', attrs: { d: 'M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2', key: 'up-body' } },
    { tag: 'circle', attrs: { cx: '9', cy: '7', r: '4', key: 'up-head' } },
    { tag: 'line', attrs: { x1: '19', x2: '19', y1: '8', y2: '14', key: 'up-v' } },
    { tag: 'line', attrs: { x1: '22', x2: '16', y1: '11', y2: '11', key: 'up-h' } },
]);

export const Users = createAnimatedIcon('Users', 'la-users', [
    { tag: 'path', attrs: { d: 'M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2', key: 'users-body' } },
    { tag: 'circle', attrs: { cx: '9', cy: '7', r: '4', key: 'users-head' } },
    { tag: 'path', attrs: { d: 'M22 21v-2a4 4 0 0 0-3-3.87', key: 'users-body2' } },
    { tag: 'path', attrs: { d: 'M16 3.13a4 4 0 0 1 0 7.75', key: 'users-head2' } },
]);

export const Volume2 = createAnimatedIcon('Volume2', 'la-volume-2', [
    {
        tag: 'path',
        attrs: {
            d: 'M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z',
            key: 'vol-body-on',
        },
    },
    { tag: 'path', attrs: { class: 'la-wave-1', d: 'M16 9a5 5 0 0 1 0 6', key: 'vol-wave-1' } },
    { tag: 'path', attrs: { class: 'la-wave-2', d: 'M19.364 18.364a9 9 0 0 0 0-12.728', key: 'vol-wave-2' } },
]);

export const VolumeX = createAnimatedIcon('VolumeX', 'la-volume-x', [
    {
        tag: 'path',
        attrs: {
            d: 'M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z',
            key: 'vol-body-off',
        },
    },
    {
        tag: 'g',
        attrs: { class: 'la-part' },
        children: [
            { tag: 'line', attrs: { x1: '22', x2: '16', y1: '9', y2: '15', key: 'vol-mute-1' } },
            { tag: 'line', attrs: { x1: '16', x2: '22', y1: '9', y2: '15', key: 'vol-mute-2' } },
        ],
    },
]);

export const MessageSquare = createAnimatedIcon('MessageSquare', 'la-message-square', [
    {
        tag: 'path',
        attrs: {
            class: 'la-stroke-1',
            d: 'M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z',
            pathLength: 1,
            key: 'ms1',
        },
    },
]);

export const Plug = createAnimatedIcon('Plug', 'la-plug', [
    { tag: 'path', attrs: { class: 'la-stroke-1', d: 'M12 22v-5', pathLength: 1, key: 'pl1' } },
    { tag: 'path', attrs: { class: 'la-stroke-1', d: 'M9 8V2', pathLength: 1, key: 'pl2' } },
    { tag: 'path', attrs: { class: 'la-stroke-1', d: 'M15 8V2', pathLength: 1, key: 'pl3' } },
    {
        tag: 'path',
        attrs: {
            class: 'la-stroke-2',
            d: 'M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z',
            pathLength: 1,
            key: 'pl4',
        },
    },
]);

export const Send = createAnimatedIcon('Send', 'la-send', [
    {
        tag: 'path',
        attrs: {
            class: 'la-stroke-1',
            d: 'M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.18a2 2 0 0 1 1.112 1.11z',
            pathLength: 1,
            key: 'sn1',
        },
    },
    { tag: 'path', attrs: { class: 'la-stroke-2', d: 'm21.854 2.147-10.94 10.939', pathLength: 1, key: 'sn2' } },
]);

export const X = createAnimatedIcon('X', 'la-x', [
    { tag: 'path', attrs: { class: 'la-stroke-1', d: 'M18 6 6 18', pathLength: 1, key: '1bl5f8' } },
    { tag: 'path', attrs: { class: 'la-stroke-2', d: 'm6 6 12 12', pathLength: 1, key: 'd8bk6v' } },
]);

export const XCircle = createAnimatedIcon('XCircle', 'la-x-circle', [
    { tag: 'circle', attrs: { class: 'la-circle', cx: '12', cy: '12', r: '10', key: '1mglay' } },
    { tag: 'path', attrs: { class: 'la-stroke-1', d: 'm15 9-6 6', pathLength: 1, key: '1uzhvr' } },
    { tag: 'path', attrs: { class: 'la-stroke-2', d: 'm9 9 6 6', pathLength: 1, key: 'z0biqf' } },
]);

export const Zap = createAnimatedIcon('Zap', 'la-part', [
    {
        tag: 'path',
        attrs: {
            class: 'la-part',
            d: 'M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z',
            key: 'zap-1',
        },
    },
]);

export const Printer = createAnimatedIcon('Printer', 'la-part', [
    {
        tag: 'path',
        attrs: { d: 'M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2', key: 'pr-1' },
    },
    { tag: 'path', attrs: { d: 'M6 9V3a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v6', key: 'pr-2' } },
    { tag: 'rect', attrs: { x: '6', y: '14', width: '12', height: '8', rx: '1', key: 'pr-3' } },
]);

export const FileSpreadsheet = createAnimatedIcon('FileSpreadsheet', 'la-part', [
    {
        tag: 'path',
        attrs: {
            d: 'M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z',
            key: 'fs-1',
        },
    },
    { tag: 'path', attrs: { d: 'M14 2v5a1 1 0 0 0 1 1h5', key: 'fs-2' } },
    { tag: 'path', attrs: { d: 'M8 13h2', key: 'fs-3' } },
    { tag: 'path', attrs: { d: 'M14 13h2', key: 'fs-4' } },
    { tag: 'path', attrs: { d: 'M8 17h2', key: 'fs-5' } },
    { tag: 'path', attrs: { d: 'M14 17h2', key: 'fs-6' } },
]);

export const Wifi = createAnimatedIcon('Wifi', 'la-part', [
    { tag: 'path', attrs: { d: 'M12 20h.01', key: 'wf-1' } },
    { tag: 'path', attrs: { d: 'M2 8.82a15 15 0 0 1 20 0', key: 'wf-2' } },
    { tag: 'path', attrs: { d: 'M5 12.859a10 10 0 0 1 14 0', key: 'wf-3' } },
    { tag: 'path', attrs: { d: 'M8.5 16.429a5 5 0 0 1 7 0', key: 'wf-4' } },
]);

export const WifiOff = createAnimatedIcon('WifiOff', 'la-part', [
    { tag: 'path', attrs: { d: 'M12 20h.01', key: 'wfo-1' } },
    { tag: 'path', attrs: { d: 'M8.5 16.429a5 5 0 0 1 7 0', key: 'wfo-2' } },
    { tag: 'path', attrs: { d: 'M5 12.859a10 10 0 0 1 5.17-2.69', key: 'wfo-3' } },
    { tag: 'path', attrs: { d: 'M19 12.859a10 10 0 0 0-2.007-1.523', key: 'wfo-4' } },
    { tag: 'path', attrs: { d: 'M2 8.82a15 15 0 0 1 4.177-2.643', key: 'wfo-5' } },
    { tag: 'path', attrs: { d: 'M22 8.82a15 15 0 0 0-11.288-3.764', key: 'wfo-6' } },
    { tag: 'path', attrs: { d: 'm2 2 20 20', key: 'wfo-7' } },
]);

export const Ban = createAnimatedIcon('Ban', 'la-part', [
    { tag: 'circle', attrs: { cx: '12', cy: '12', r: '10', key: 'bn-1' } },
    { tag: 'path', attrs: { d: 'm4.9 4.9 14.2 14.2', key: 'bn-2' } },
]);

export const UserCheck = createAnimatedIcon('UserCheck', 'la-part', [
    { tag: 'path', attrs: { d: 'M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2', key: 'uc-1' } },
    { tag: 'circle', attrs: { cx: '9', cy: '7', r: '4', key: 'uc-2' } },
    { tag: 'path', attrs: { d: 'm16 11 2 2 4-4', key: 'uc-3' } },
]);

export const Smartphone = createAnimatedIcon('Smartphone', 'la-part', [
    { tag: 'rect', attrs: { width: '14', height: '20', x: '5', y: '2', rx: '2', ry: '2', key: 'sm-1' } },
    { tag: 'path', attrs: { d: 'M12 18h.01', key: 'sm-2' } },
]);
