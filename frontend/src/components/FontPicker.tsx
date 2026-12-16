import React from 'react';
import { Check, ChevronDown, Search } from 'lucide-react';
import { cssFontFamily } from '../utils/appearance';
import { useI18n } from '../i18n';

/** Searchable list of installed fonts, each shown in its own typeface. */
export function FontPicker({
  value,
  onChange,
  fonts,
  defaultLabel,
  label,
}: {
  /** Empty string selects the bundled default. */
  value: string;
  onChange: (family: string) => void;
  fonts: string[];
  defaultLabel: string;
  label: string;
}) {
  const { t } = useI18n();
  const [open, setOpen] = React.useState(false);
  const [query, setQuery] = React.useState('');
  const [active, setActive] = React.useState(0);
  const wrapRef = React.useRef<HTMLDivElement | null>(null);
  const triggerRef = React.useRef<HTMLButtonElement | null>(null);
  const listRef = React.useRef<HTMLDivElement | null>(null);
  const listId = React.useId();

  const options = React.useMemo(() => {
    const q = query.trim().toLowerCase();
    // Keep a saved font selectable even if it has since been uninstalled.
    const known = value && !fonts.includes(value) ? [value, ...fonts] : fonts;
    return ['', ...known].filter((f) => !q || (f || defaultLabel).toLowerCase().includes(q));
  }, [fonts, query, value, defaultLabel]);

  React.useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (!wrapRef.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    return () => window.removeEventListener('mousedown', onPointerDown);
  }, [open]);

  React.useEffect(() => {
    if (open) listRef.current?.children[active]?.scrollIntoView({ block: 'nearest' });
  }, [open, active]);

  function openList() {
    setQuery('');
    setActive(value ? Math.max(0, fonts.indexOf(value) + 1) : 0);
    setOpen(true);
  }

  function close() {
    setOpen(false);
    triggerRef.current?.focus();
  }

  function select(family: string) {
    close();
    if (family !== value) onChange(family);
  }

  function onKeyDown(e: React.KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const step = e.key === 'ArrowDown' ? 1 : -1;
      setActive((i) => Math.min(options.length - 1, Math.max(0, i + step)));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (options[active] !== undefined) select(options[active]);
    } else if (e.key === 'Escape') {
      e.stopPropagation();
      close();
    } else if (e.key === 'Tab') {
      setOpen(false);
    }
  }

  return (
    <div ref={wrapRef} className="relative w-full sm:w-[240px]">
      <button
        ref={triggerRef}
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={label}
        onClick={() => (open ? setOpen(false) : openList())}
        style={{ fontFamily: cssFontFamily(value) || undefined }}
        className="flex h-[34px] w-full items-center justify-between gap-2 rounded-md border border-[var(--ds-hairline-strong)] bg-[var(--ds-input)] px-3 text-left text-sm text-[var(--ds-fg)] cursor-pointer"
      >
        <span className="min-w-0 flex-1 truncate">{value || defaultLabel}</span>
        <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
      </button>

      {open && (
        <div className="shadow-[var(--ds-workspace-shadow)] animate-toast-in absolute right-0 left-0 z-50 mt-1 overflow-hidden rounded-lg border border-[var(--ds-hairline-strong)] bg-[var(--ds-canvas)]">
          <div className="relative border-b border-[var(--ds-hairline)]">
            <Search className="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-[var(--ds-fg-3)]" />
            <input
              autoFocus
              role="combobox"
              aria-expanded
              aria-controls={listId}
              aria-activedescendant={options.length > 0 ? `${listId}-${active}` : undefined}
              aria-label={t('settings.searchFontAria')}
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setActive(0);
              }}
              onKeyDown={onKeyDown}
              placeholder={t('settings.searchFontPlaceholder')}
              className="h-9 w-full bg-transparent pr-3 pl-8 text-xs text-[var(--ds-fg)] placeholder:text-[var(--ds-fg-3)] focus:outline-none"
            />
          </div>
          <div
            ref={listRef}
            id={listId}
            role="listbox"
            aria-label={label}
            className="max-h-[240px] overflow-y-auto p-1"
          >
            {options.map((family, idx) => (
              <div
                key={family || 'default'}
                id={`${listId}-${idx}`}
                role="option"
                aria-selected={family === value}
                onClick={() => select(family)}
                onMouseMove={() => setActive(idx)}
                style={{ fontFamily: cssFontFamily(family) || undefined }}
                // Off-screen rows skip layout, so their fonts are not loaded until scrolled to.
                className={`flex h-8 items-center justify-between gap-2 rounded-sm px-2.5 text-sm cursor-pointer [contain-intrinsic-size:auto_32px] [content-visibility:auto] ${
                  family === value ? 'text-[var(--ds-accent-text)]' : 'text-[var(--ds-fg)]'
                } ${idx === active ? 'bg-[var(--ds-hover)]' : ''}`}
              >
                <span className="truncate">{family || defaultLabel}</span>
                {family === value && <Check className="h-3.5 w-3.5 shrink-0" />}
              </div>
            ))}
          </div>
          {options.length === 0 && (
            <p className="px-3 pb-3 text-center text-xs text-[var(--ds-fg-3)]">
              {t('settings.noMatchingFont')}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
