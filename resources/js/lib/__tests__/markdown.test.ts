import { describe, expect, it } from 'vite-plus/test';

import { renderMarkdownWithMath } from '@/lib/markdown';

describe('renderMarkdownWithMath', () => {
    it('renders markdown formatting and inline/display KaTeX formulas', () => {
        const html = renderMarkdownWithMath('Compute $x^2 + y^2$ and:\n\n$$\\frac{a}{b}$$');
        expect(html).toContain('class="katex"');
        expect(html).toContain('class="katex-display"');
        expect(html).toContain('Compute');
    });

    it('preserves dollar signs inside inline code and fenced code blocks', () => {
        const html = renderMarkdownWithMath('Use `$HOME/bin` and ```bash\necho $PATH\n```');
        expect(html).not.toContain('class="katex"');
        expect(html).toContain('$HOME/bin');
        expect(html).toContain('$PATH');
    });

    it('sanitizes unsafe script tags and event handlers', () => {
        const html = renderMarkdownWithMath('Hello <script>alert(1)</script><img src="x" onerror="alert(2)">');
        expect(html).not.toContain('<script');
        expect(html).not.toContain('onerror');
    });

    it('returns empty string for blank input', () => {
        expect(renderMarkdownWithMath('   \n  ')).toBe('');
    });
});
