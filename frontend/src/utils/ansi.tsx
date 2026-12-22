import React from 'react';
import { useI18n } from '../i18n';

interface AnsiStyle {
  fg?: string;
  bg?: string;
  bold?: boolean;
  dim?: boolean;
  italic?: boolean;
  underline?: boolean;
}

interface AnsiSpan {
  text: string;
  style: AnsiStyle;
}

// Balanced dark-terminal palette harmonized with Swiss carbon terminal background
const ANSI_STANDARD: Record<number, string> = {
  30: 'var(--ansi-30, #64748b)',
  31: 'var(--ansi-31, #f87171)',
  32: 'var(--ansi-32, #4ade80)',
  33: 'var(--ansi-33, #fbbf24)',
  34: 'var(--ansi-34, #60a5fa)',
  35: 'var(--ansi-35, #c084fc)',
  36: 'var(--ansi-36, #22d3ee)',
  37: 'var(--ansi-37, #e2e8f0)',
  90: 'var(--ansi-90, #94a3b8)',
  91: 'var(--ansi-91, #fca5a5)',
  92: 'var(--ansi-92, #86efac)',
  93: 'var(--ansi-93, #fde68a)',
  94: 'var(--ansi-94, #93c5fd)',
  95: 'var(--ansi-95, #d8b4fe)',
  96: 'var(--ansi-96, #67e8f9)',
  97: 'var(--ansi-97, #f8fafc)',
};

const ANSI_BG: Record<number, string> = {
  40: 'rgba(15, 23, 42, 0.85)',
  41: 'rgba(239, 68, 68, 0.28)',
  42: 'rgba(34, 197, 94, 0.25)',
  43: 'rgba(245, 158, 11, 0.25)',
  44: 'rgba(59, 130, 246, 0.28)',
  45: 'rgba(168, 85, 247, 0.28)',
  46: 'rgba(6, 182, 212, 0.25)',
  47: 'rgba(226, 232, 240, 0.2)',
  100: 'rgba(100, 116, 139, 0.3)',
  101: 'rgba(248, 113, 113, 0.3)',
  102: 'rgba(74, 222, 128, 0.28)',
  103: 'rgba(251, 191, 36, 0.28)',
  104: 'rgba(96, 165, 250, 0.3)',
  105: 'rgba(192, 132, 252, 0.3)',
  106: 'rgba(34, 211, 238, 0.28)',
  107: 'rgba(248, 250, 252, 0.25)',
};

function color256(n: number): string {
  if (n < 8) return ANSI_STANDARD[30 + n] ?? '#e2e8f0';
  if (n < 16) return ANSI_STANDARD[90 + (n - 8)] ?? '#f8fafc';
  if (n < 232) {
    const idx = n - 16;
    const r = Math.floor(idx / 36);
    const g = Math.floor((idx % 36) / 6);
    const b = idx % 6;
    const toByte = (v: number) => (v === 0 ? 0 : 55 + v * 40);
    return `rgb(${toByte(r)}, ${toByte(g)}, ${toByte(b)})`;
  }
  const gray = 8 + (n - 232) * 10;
  return `rgb(${gray}, ${gray}, ${gray})`;
}

// eslint-disable-next-line no-control-regex
const ANSI_REGEX = /\x1b\[([0-9;]*)m|\x1b\[[0-9;?]*[A-LN-Za-z]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g;
const URL_REGEX = /(https?:\/\/(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\]|[0-9]{1,3}(?:\.[0-9]{1,3}){3}):[0-9]{2,5}(?:\/[^\s"'<>)\],]*)?)/g;

export function stripAnsiCodes(raw: string): string {
  return raw.replace(ANSI_REGEX, '');
}

export function parseAnsiSpans(raw: string): AnsiSpan[] {
  const spans: AnsiSpan[] = [];
  let style: AnsiStyle = {};
  let lastIndex = 0;

  ANSI_REGEX.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = ANSI_REGEX.exec(raw)) !== null) {
    if (match.index > lastIndex) {
      spans.push({ text: raw.slice(lastIndex, match.index), style: { ...style } });
    }
    lastIndex = ANSI_REGEX.lastIndex;

    const paramsStr = match[1];
    if (paramsStr === undefined) {
      // Non-SGR escape sequence (cursor move / OSC title), silently stripped
      continue;
    }

    const codes = paramsStr === '' ? [0] : paramsStr.split(';').map((s) => Number.parseInt(s, 10) || 0);
    for (let i = 0; i < codes.length; i++) {
      const c = codes[i];
      if (c === 0) {
        style = {};
      } else if (c === 1) {
        style.bold = true;
      } else if (c === 2) {
        style.dim = true;
      } else if (c === 3) {
        style.italic = true;
      } else if (c === 4) {
        style.underline = true;
      } else if (c === 22) {
        style.bold = false;
        style.dim = false;
      } else if (c === 23) {
        style.italic = false;
      } else if (c === 24) {
        style.underline = false;
      } else if (c === 39) {
        style.fg = undefined;
      } else if (c === 49) {
        style.bg = undefined;
      } else if (ANSI_STANDARD[c]) {
        style.fg = ANSI_STANDARD[c];
      } else if (ANSI_BG[c]) {
        style.bg = ANSI_BG[c];
      } else if ((c === 38 || c === 48) && i + 1 < codes.length) {
        const isFg = c === 38;
        if (codes[i + 1] === 5 && i + 2 < codes.length) {
          const col = color256(codes[i + 2]);
          if (isFg) style.fg = col;
          else style.bg = col;
          i += 2;
        } else if (codes[i + 1] === 2 && i + 4 < codes.length) {
          const col = `rgb(${codes[i + 2]}, ${codes[i + 3]}, ${codes[i + 4]})`;
          if (isFg) style.fg = col;
          else style.bg = col;
          i += 4;
        }
      }
    }
  }

  if (lastIndex < raw.length) {
    spans.push({ text: raw.slice(lastIndex), style: { ...style } });
  }
  return spans;
}

function renderTextWithUrlsAndHighlight(
  text: string,
  searchQuery: string,
  onOpenUrl: (url: string) => void,
  openUrlTitle: (url: string) => string,
): React.ReactNode {
  const parts = text.split(URL_REGEX);
  const q = searchQuery.trim().toLowerCase();

  return parts.map((part, idx) => {
    if (!part) return null;
    if (idx % 2 === 1) {
      const normalizedUrl = part.replace('0.0.0.0', 'localhost').replace('[::1]', 'localhost');
      return (
        <button
          key={idx}
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onOpenUrl(normalizedUrl);
          }}
          title={openUrlTitle(normalizedUrl)}
          className="inline cursor-pointer underline decoration-cyan-400/60 underline-offset-2 text-cyan-300 [@media(hover:hover)]:hover:text-cyan-200"
        >
          {part}
        </button>
      );
    }

    if (!q) return <React.Fragment key={idx}>{part}</React.Fragment>;

    const lower = part.toLowerCase();
    const pieces: React.ReactNode[] = [];
    let cursor = 0;
    let found = lower.indexOf(q, cursor);
    let keyIdx = 0;
    while (found !== -1) {
      if (found > cursor) {
        pieces.push(part.slice(cursor, found));
      }
      pieces.push(
        <mark
          key={keyIdx++}
          className="rounded-[2px] bg-amber-400/35 px-0.5 text-amber-100"
        >
          {part.slice(found, found + q.length)}
        </mark>,
      );
      cursor = found + q.length;
      found = lower.indexOf(q, cursor);
    }
    if (cursor < part.length) {
      pieces.push(part.slice(cursor));
    }
    return <React.Fragment key={idx}>{pieces}</React.Fragment>;
  });
}

export const AnsiLine = React.memo(function AnsiLine({
  text,
  level,
  searchQuery,
  onOpenUrl,
}: {
  text: string;
  level: string;
  searchQuery: string;
  onOpenUrl: (url: string) => void;
}) {
  const { t } = useI18n();
  const spans = React.useMemo(() => parseAnsiSpans(text), [text]);
  if (spans.length === 0) return null;
  // An ANSI reset within a colored line should restore the terminal's normal text.
  const severity =
    level === 'error' ? ANSI_STANDARD[31] : level === 'warn' ? ANSI_STANDARD[33] : undefined;
  const fallback =
    severity && !spans.some(({ style }) => style.fg || style.bg) ? severity : undefined;
  const openUrlTitle = (url: string) => t('ports.openInBrowser', { url });

  return (
    <>
      {spans.map((span, idx) => {
        const inlineStyle: React.CSSProperties = {};
        if (span.style.fg || fallback) inlineStyle.color = span.style.fg ?? fallback;
        if (span.style.bg) inlineStyle.backgroundColor = span.style.bg;
        if (span.style.bold) inlineStyle.fontWeight = 600;
        if (span.style.dim) inlineStyle.opacity = 0.65;
        if (span.style.italic) inlineStyle.fontStyle = 'italic';
        if (span.style.underline) inlineStyle.textDecoration = 'underline';

        const hasStyle = Object.keys(inlineStyle).length > 0;
        const content = renderTextWithUrlsAndHighlight(span.text, searchQuery, onOpenUrl, openUrlTitle);
        return hasStyle ? (
          <span key={idx} style={inlineStyle}>
            {content}
          </span>
        ) : (
          <React.Fragment key={idx}>{content}</React.Fragment>
        );
      })}
    </>
  );
});
