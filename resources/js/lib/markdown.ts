import DOMPurify from 'dompurify';
import katex from 'katex';
import { Marked } from 'marked';

const markdown = new Marked({
    gfm: true,
    breaks: true,
});

export interface RenderMarkdownOptions {
    inline?: boolean;
}

function renderKatexExpression(expr: string, displayMode: boolean): string {
    return katex.renderToString(expr, {
        displayMode,
        throwOnError: false,
        strict: 'ignore',
        trust: false,
        output: 'htmlAndMathml',
    });
}

function fallbackSanitizeHtml(html: string): string {
    return html
        .replace(/<\s*(script|style|iframe|form|input|textarea|select|button)\b[^>]*>[\s\S]*?<\s*\/\s*\1\s*>/gi, '')
        .replace(/<\s*(script|style|iframe|form|input|textarea|select|button)\b[^>]*\/?>/gi, '')
        .replace(/\s+on[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '')
        .replace(/\s+(href|src)\s*=\s*(?:"javascript:[^"]*"|'javascript:[^']*')/gi, '');
}

function sanitizeHtml(rawHtml: string): string {
    if (typeof window !== 'undefined' && DOMPurify.isSupported) {
        return DOMPurify.sanitize(rawHtml, {
            USE_PROFILES: { html: true },
            FORBID_TAGS: ['style', 'script', 'iframe', 'form', 'input', 'textarea', 'select', 'button'],
            FORBID_ATTR: ['style', 'onerror', 'onload'],
        });
    }

    return fallbackSanitizeHtml(rawHtml);
}

export function renderMarkdownWithMath(content: string, options?: RenderMarkdownOptions): string {
    const source = content.trim();
    if (!source) {
        return '';
    }

    const codeTokens: string[] = [];
    const mathTokens: string[] = [];

    const stashCode = (match: string): string => {
        const index = codeTokens.length;
        codeTokens.push(match);
        return `GABAYCODE${index}END`;
    };

    const stashMath = (expr: string, displayMode: boolean): string => {
        const index = mathTokens.length;
        mathTokens.push(renderKatexExpression(expr.trim(), displayMode));
        return `GABAYMATH${index}END`;
    };

    // Protect fenced code blocks and inline code spans before math extraction.
    let working = source.replace(/```[\s\S]*?```|~~~[\s\S]*?~~~/g, stashCode);
    working = working.replace(/`+[^`\n]+?`+/g, stashCode);

    // Protect escaped dollar signs (`\$`) as literal `$`.
    working = working.replace(/\\\$/g, 'GABAYDOLLAREND');

    // Extract display math (`$$...$$`).
    working = working.replace(/\$\$([\s\S]+?)\$\$/g, (_full, inner: string) => {
        if (!inner.trim()) {
            return _full;
        }
        return stashMath(inner, true);
    });

    // Extract inline math (`$...$`) with non-whitespace boundaries to avoid currency false positives.
    working = working.replace(
        /(^|[^$\\])\$([^\s$\n](?:[^\n$]*?[^\s$\n])?)\$(?!\d)/g,
        (_full, prefix: string, inner: string) => {
            return `${prefix}${stashMath(inner, false)}`;
        },
    );

    working = working.replace(/GABAYDOLLAREND/g, '$');
    working = working.replace(/GABAYCODE(\d+)END/g, (_full, idx: string) => codeTokens[Number(idx)] ?? '');

    const rawHtml = options?.inline
        ? markdown.parseInline(working, { async: false })
        : markdown.parse(working, { async: false });

    const sanitized = sanitizeHtml(rawHtml);

    return sanitized.replace(/GABAYMATH(\d+)END/g, (_full, idx: string) => mathTokens[Number(idx)] ?? '');
}
