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

export const Loader2 = createAnimatedIcon('Loader2', 'la-loader', [
    { tag: 'path', attrs: { class: 'la-part', d: 'M21 12a9 9 0 1 1-6.219-8.56', key: '13zald' } },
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

export const X = createAnimatedIcon('X', 'la-x', [
    { tag: 'path', attrs: { class: 'la-stroke-1', d: 'M18 6 6 18', pathLength: 1, key: '1bl5f8' } },
    { tag: 'path', attrs: { class: 'la-stroke-2', d: 'm6 6 12 12', pathLength: 1, key: 'd8bk6v' } },
]);

export const XCircle = createAnimatedIcon('XCircle', 'la-x-circle', [
    { tag: 'circle', attrs: { class: 'la-circle', cx: '12', cy: '12', r: '10', key: '1mglay' } },
    { tag: 'path', attrs: { class: 'la-stroke-1', d: 'm15 9-6 6', pathLength: 1, key: '1uzhvr' } },
    { tag: 'path', attrs: { class: 'la-stroke-2', d: 'm9 9 6 6', pathLength: 1, key: 'z0biqf' } },
]);
