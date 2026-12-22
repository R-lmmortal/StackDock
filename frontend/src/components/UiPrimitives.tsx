import React from 'react';
import {
  AlertTriangle,
  Box,
  Braces,
  Check,
  ChevronDown,
  Code2,
  Coffee,
  Copy,
  FileArchive,
  Globe,
  RotateCcw,
  Terminal,
  Trash2,
  X,
} from 'lucide-react';
import { t, useI18n } from '../i18n';

export function StatusDot({
  tone,
  pulse = false,
  size = 'md',
}: {
  tone: 'ok' | 'warn' | 'danger' | 'muted' | 'accent';
  pulse?: boolean;
  size?: 'sm' | 'md';
}) {
  const color =
    tone === 'ok'
      ? 'bg-[var(--ds-ok)]'
      : tone === 'warn'
        ? 'bg-[var(--ds-warn)]'
        : tone === 'danger'
          ? 'bg-[var(--ds-danger)]'
          : tone === 'accent'
            ? 'bg-[var(--ds-accent)]'
            : 'bg-[var(--ds-fg-3)]/55';

  const halo =
    tone === 'ok'
      ? 'bg-[var(--ds-ok)]/25'
      : tone === 'warn'
        ? 'bg-[var(--ds-warn)]/25'
        : tone === 'danger'
          ? 'bg-[var(--ds-danger)]/25'
          : tone === 'accent'
            ? 'bg-[var(--ds-accent)]/25'
            : 'bg-transparent';

  const coreSize = size === 'sm' ? 'h-[6px] w-[6px]' : 'h-[7px] w-[7px]';
  const wrapSize = size === 'sm' ? 'h-2.5 w-2.5' : 'h-3 w-3';

  if (pulse) {
    return (
      <span
        className={`relative inline-flex ${wrapSize} shrink-0 items-center justify-center`}
        aria-hidden="true"
      >
        <span className={`absolute inset-0 rounded-full ${halo} animate-live-dot`} />
        <span className={`relative inline-block ${coreSize} rounded-full ${color}`} />
      </span>
    );
  }

  return (
    <span
      className={`inline-block ${coreSize} shrink-0 rounded-full ${color}`}
      aria-hidden="true"
    />
  );
}

/**
 * Apple-style squircle service identity badge so Frontend (Node), Java (Maven/Gradle),
 * JAR, Python, Go, and Custom services are immediately recognizable without reading text labels.
 */
export function ServiceIconBadge({
  kind,
  status,
  size = 'sm',
}: {
  kind: string;
  status?: string;
  size?: 'sm' | 'md';
}) {
  const isNode = kind === 'node';
  const isJava = kind === 'java_maven' || kind === 'java_gradle';
  const isJar = kind === 'java_jar';
  const isPython = kind === 'python';
  const isGo = kind === 'go';

  const palette = isNode
    ? 'bg-emerald-500/[0.12] text-[var(--ds-ok-text)] ring-1 ring-inset ring-emerald-500/20'
    : isJava
      ? 'bg-amber-500/[0.12] text-[var(--ds-warn-text)] ring-1 ring-inset ring-amber-500/20'
      : isPython || isGo || isJar
        ? 'bg-sky-500/[0.12] text-[var(--ds-accent-text)] ring-1 ring-inset ring-sky-500/20'
        : 'bg-[var(--ds-surface)] text-[var(--ds-fg-2)] ring-1 ring-inset ring-[var(--ds-hairline-strong)]';

  const boxSize = size === 'md' ? 'h-9 w-9 rounded-lg' : 'h-7 w-7 rounded-md';
  const iconSize = size === 'md' ? 'h-4 w-4' : 'h-3.5 w-3.5';

  const Icon = isNode
    ? Globe
    : isJava
      ? Coffee
      : isPython
        ? Code2
        : isGo
          ? Braces
          : isJar
            ? FileArchive
            : kind === 'custom'
              ? Terminal
              : Box;

  const statusTone: 'ok' | 'warn' | 'danger' | 'muted' | null =
    status === 'running'
      ? 'ok'
      : status === 'starting' || status === 'stopping'
        ? 'warn'
        : status === 'crashed'
          ? 'danger'
          : status === 'stopped'
            ? 'muted'
            : null;

  return (
    <span
      className={`shadow-[var(--ds-inset-top)] relative inline-flex ${boxSize} shrink-0 items-center justify-center ${palette}`}
    >
      <Icon className={iconSize} />
      {statusTone && (
        <span className="absolute -right-0.5 -bottom-0.5 flex h-2.5 w-2.5 items-center justify-center rounded-full bg-[var(--ds-canvas)]">
          <StatusDot
            tone={statusTone}
            size="sm"
            pulse={status === 'running' || status === 'starting'}
          />
        </span>
      )}
    </span>
  );
}

export function Kbd({
  children,
  className = '',
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <kbd
      className={`inline-flex items-center justify-center rounded-sm bg-[var(--ds-surface)] px-1.5 py-[1.5px] font-mono-code text-2xs leading-4 text-[var(--ds-fg-3)] ring-1 ring-inset ring-[var(--ds-hairline-strong)] ${className}`}
    >
      {children}
    </kbd>
  );
}

export function Tag({
  children,
  tone = 'neutral',
}: {
  children: React.ReactNode;
  tone?: 'neutral' | 'warn' | 'ok' | 'danger' | 'accent';
}) {
  const styles =
    tone === 'warn'
      ? 'bg-[var(--ds-warn-soft)] text-[var(--ds-warn-text)]'
      : tone === 'ok'
        ? 'bg-[var(--ds-ok-soft)] text-[var(--ds-ok-text)]'
        : tone === 'danger'
          ? 'bg-[var(--ds-danger-soft)] text-[var(--ds-danger-text)]'
          : tone === 'accent'
            ? 'bg-[var(--ds-accent-soft)] text-[var(--ds-accent-text)]'
            : 'bg-[var(--ds-surface)] text-[var(--ds-fg-2)]';
  return (
    <span
      className={`inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-sm px-2 py-[2px] text-2xs font-medium leading-4 ${styles}`}
    >
      {children}
    </span>
  );
}

export function SegmentedControl<T extends string>({
  value,
  onChange,
  options,
  size = 'sm',
}: {
  value: T;
  onChange: (next: T) => void;
  options: Array<{ value: T; label: string; count?: number; tone?: 'danger' | 'ok' }>;
  size?: 'xs' | 'sm';
}) {
  const pad = size === 'xs' ? 'px-2.5 py-1 text-xs' : 'px-3 py-1 text-xs';
  return (
    <div className="inline-flex items-center rounded-md bg-[var(--ds-surface)] p-[3px] ring-1 ring-inset ring-[var(--ds-hairline)]">
      {options.map((opt) => {
        const active = value === opt.value;
        return (
          <button
            key={opt.value}
            type="button"
            onClick={() => onChange(opt.value)}
            style={active ? { boxShadow: 'var(--ds-seg-shadow)' } : undefined}
            className={`inline-flex items-center gap-1.5 rounded-sm font-medium leading-none active:scale-[0.97] transition-[transform,background-color,color] duration-150 cursor-pointer ${pad} ${
              active
                ? 'bg-[var(--ds-surface-raised)] text-[var(--ds-fg)]'
                : 'text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:text-[var(--ds-fg)]'
            }`}
          >
            <span>{opt.label}</span>
            {opt.count !== undefined && (
              <span
                className={`tabular-nums font-mono-code text-2xs ${
                  opt.tone === 'danger' && opt.count > 0
                    ? 'text-[var(--ds-danger-text)]'
                    : opt.tone === 'ok' && opt.count > 0
                      ? 'text-[var(--ds-ok-text)]'
                      : 'text-[var(--ds-fg-3)]'
                }`}
              >
                {opt.count}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}

export function AppleSwitch({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-[22px] w-[38px] shrink-0 items-center rounded-full active:scale-95 transition-[transform,background-color] duration-150 cursor-pointer ${
        checked ? 'bg-[var(--ds-ok)]' : 'bg-[var(--ds-hairline-strong)]'
      }`}
    >
      <span
        style={{ boxShadow: '0 1px 3px rgba(0,0,0,0.28)' }}
        className={`block h-[18px] w-[18px] rounded-full bg-white transition-transform duration-150 ease-out ${
          checked ? 'translate-x-[18px]' : 'translate-x-[2px]'
        }`}
      />
    </button>
  );
}

export function Button({
  children,
  variant = 'secondary',
  size = 'md',
  className = '',
  ...props
}: React.ButtonHTMLAttributes<HTMLButtonElement> & {
  /** `stop` looks neutral and turns red on hover, so red at rest always means a real problem. */
  variant?: 'primary' | 'accent' | 'success' | 'secondary' | 'stop' | 'danger' | 'ghost';
  size?: 'xs' | 'sm' | 'md';
}) {
  const base =
    'inline-flex items-center justify-center gap-1.5 font-medium leading-none select-none whitespace-nowrap disabled:opacity-40 disabled:pointer-events-none active:scale-[0.97] transition-[transform,background-color,color,opacity] duration-150 ease-out cursor-pointer';
  const sz =
    size === 'xs'
      ? 'h-7 rounded-sm px-2.5 text-xs'
      : size === 'sm'
        ? 'h-8 rounded-md px-3 text-xs'
        : 'h-[34px] rounded-md px-3.5 text-sm';
  const neutral =
    'bg-[var(--ds-surface-raised)] text-[var(--ds-fg)] ring-1 ring-inset ring-[var(--ds-control-border)] shadow-[var(--ds-card-shadow)]';
  const filled = 'text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.22),0_1px_2px_rgba(0,0,0,0.16)]';
  const v =
    variant === 'primary'
      ? 'bg-[var(--ds-cta-bg)] text-[var(--ds-cta-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-cta-hover)]'
      : variant === 'accent'
        ? `bg-[var(--ds-accent)] ${filled} [@media(hover:hover)]:hover:bg-[var(--ds-accent-hover)]`
        : variant === 'success'
          ? `bg-[var(--ds-ok)] ${filled} [@media(hover:hover)]:hover:opacity-92`
          : variant === 'danger'
            ? 'bg-[var(--ds-danger-soft)] text-[var(--ds-danger-text)] [@media(hover:hover)]:hover:opacity-90'
            : variant === 'ghost'
              ? 'bg-transparent text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)]'
              : variant === 'stop'
                ? `${neutral} [@media(hover:hover)]:hover:bg-[var(--ds-danger-soft)] [@media(hover:hover)]:hover:text-[var(--ds-danger-text)]`
                : `${neutral} [@media(hover:hover)]:hover:bg-[var(--ds-surface)]`;

  return (
    <button
      className={`${base} ${sz} ${v} ${className}`}
      {...props}
    >
      {children}
    </button>
  );
}

export function CopyButton({
  text,
  label,
  compact = false,
  onDark = false,
  disabled = false,
}: {
  /** Pass a function when the text is expensive to build; it only runs on click. */
  text: string | (() => string);
  label?: string;
  compact?: boolean;
  onDark?: boolean;
  disabled?: boolean;
}) {
  const { t: tr } = useI18n();
  const resolvedLabel = label ?? tr('common.copy');
  const [copied, setCopied] = React.useState(false);

  async function onCopy() {
    if (disabled) return;
    try {
      await navigator.clipboard.writeText(typeof text === 'function' ? text() : text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // Ignore clipboard error
    }
  }

  return (
    <Button
      type="button"
      variant="ghost"
      size="xs"
      disabled={disabled}
      onClick={onCopy}
      aria-label={resolvedLabel}
      title={copied ? tr('common.copied') : resolvedLabel}
      className={
        onDark
          ? 'text-white/70 [@media(hover:hover)]:hover:bg-white/[0.10] [@media(hover:hover)]:hover:text-white'
          : 'text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:text-[var(--ds-fg)]'
      }
    >
      {copied ? (
        <Check className={`h-3.5 w-3.5 ${onDark ? 'text-emerald-400' : 'text-[var(--ds-ok)]'}`} />
      ) : (
        <Copy className="h-3.5 w-3.5" />
      )}
      {!compact && <span>{copied ? tr('common.copied') : resolvedLabel}</span>}
    </Button>
  );
}

/** Two-step click: the first one arms for a moment, the second one runs `onConfirm`. */
export function useConfirmClick(onConfirm: () => void) {
  const [armed, setArmed] = React.useState(false);
  const timerRef = React.useRef<number | null>(null);

  const disarm = React.useCallback(() => {
    setArmed(false);
    if (timerRef.current) window.clearTimeout(timerRef.current);
    timerRef.current = null;
  }, []);
  React.useEffect(
    () => () => {
      if (timerRef.current) window.clearTimeout(timerRef.current);
    },
    [],
  );

  function click(e: React.MouseEvent) {
    e.stopPropagation();
    if (armed) {
      disarm();
      onConfirm();
      return;
    }
    setArmed(true);
    timerRef.current = window.setTimeout(disarm, 2600);
  }
  return { armed, click, disarm };
}

/** Lightweight inline 2-step delete button with uniform height & typography to prevent layout jitter. */
export function ConfirmDeleteButton({
  onConfirm,
  label,
  confirmLabel,
  size = 'xs',
  compact = false,
  quiet = false,
  className = '',
}: {
  onConfirm: () => void;
  label?: string;
  confirmLabel?: string;
  size?: 'xs' | 'sm';
  compact?: boolean;
  /** Stay neutral until hovered or armed. */
  quiet?: boolean;
  className?: string;
}) {
  const { t: tr } = useI18n();
  const resolvedConfirm = confirmLabel ?? tr('common.confirm');
  const { armed, click, disarm } = useConfirmClick(onConfirm);

  return (
    <Button
      type="button"
      size={size}
      variant={armed ? 'danger' : compact ? 'ghost' : quiet ? 'stop' : 'danger'}
      onClick={click}
      onBlur={disarm}
      aria-label={armed ? resolvedConfirm : (label ?? tr('common.delete'))}
      title={armed ? resolvedConfirm : (label ?? tr('common.delete'))}
      className={`${compact && !armed ? 'text-[var(--ds-fg-3)] [@media(hover:hover)]:hover:text-[var(--ds-danger-text)]' : ''} ${className}`}
    >
      <Trash2 className="h-3.5 w-3.5" />
      {armed ? <span>{resolvedConfirm}</span> : label ? <span>{label}</span> : null}
    </Button>
  );
}

export function SlideDrawer({
  open,
  title,
  subtitle,
  onClose,
  widthClass = 'max-w-[460px]',
  children,
}: {
  open: boolean;
  title: string;
  subtitle?: string;
  onClose: () => void;
  widthClass?: string;
  children: React.ReactNode;
}) {
  const [mounted, setMounted] = React.useState(open);
  const [entered, setEntered] = React.useState(false);

  React.useEffect(() => {
    if (open) {
      setMounted(true);
      const raf1 = window.requestAnimationFrame(() => {
        window.requestAnimationFrame(() => setEntered(true));
      });
      return () => window.cancelAnimationFrame(raf1);
    }
    setEntered(false);
    const timer = window.setTimeout(() => setMounted(false), 180);
    return () => window.clearTimeout(timer);
  }, [open]);

  React.useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!mounted) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex justify-end p-2"
      role="dialog"
      aria-modal="true"
      aria-label={title}
    >
      <div
        onClick={onClose}
        aria-hidden="true"
        className={`motion-backdrop fixed inset-0 bg-black/32 backdrop-blur-[2px] transition-opacity duration-180 ease-out ${
          entered ? 'opacity-100' : 'opacity-0'
        }`}
      />
      <aside
        className={`mac-sheet shadow-[var(--ds-drawer-shadow)] motion-drawer relative z-10 flex h-full w-full ${widthClass} flex-col overflow-hidden rounded-xl border border-[var(--ds-hairline-strong)] overscroll-contain transition-transform duration-220 [transition-timing-function:cubic-bezier(0.16,1,0.3,1)] ${
          entered ? 'translate-x-0' : 'translate-x-[104%]'
        }`}
      >
        <header className="flex shrink-0 items-start justify-between gap-3 border-b border-[var(--ds-hairline)] px-6 py-4">
          <div className="min-w-0">
            <h2 className="truncate text-base font-semibold text-[var(--ds-fg)]">
              {title}
            </h2>
            {subtitle && (
              <p className="mt-0.5 text-xs leading-relaxed text-[var(--ds-fg-3)]">{subtitle}</p>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('common.closeDrawer')}
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-[var(--ds-surface)] text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] active:scale-95 transition-[transform,background-color,color] duration-150 cursor-pointer"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </header>
        <div className="flex-1 overflow-y-auto px-6 py-5">{children}</div>
      </aside>
    </div>
  );
}

export function FieldLabel({
  label,
  hint,
  error,
  children,
}: {
  label: string;
  hint?: string;
  error?: string;
  children: React.ReactNode;
}) {
  return (
    <label className="block space-y-1.5">
      <div className="flex items-baseline justify-between gap-2">
        <span className="text-xs font-medium text-[var(--ds-fg)]">{label}</span>
        {hint && <span className="text-2xs text-[var(--ds-fg-3)]">{hint}</span>}
      </div>
      {children}
      {error && <p className="text-2xs text-[var(--ds-danger-text)]">{error}</p>}
    </label>
  );
}

export class PanelErrorBoundary extends React.Component<
  { resetKey?: string; children: React.ReactNode },
  { error: Error | null }
> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidUpdate(prevProps: { resetKey?: string }) {
    if (prevProps.resetKey !== this.props.resetKey && this.state.error) {
      this.setState({ error: null });
    }
  }

  render() {
    if (!this.state.error) {
      return this.props.children;
    }
    return (
      <div className="flex h-full flex-col items-center justify-center px-8 py-10">
        <div className="max-w-md space-y-3 rounded-xl border border-[var(--ds-danger)]/30 bg-[var(--ds-surface)] p-6">
          <div className="flex items-center gap-2 text-base font-semibold text-[var(--ds-danger-text)]">
            <AlertTriangle className="h-4 w-4 shrink-0" />
            <span>{t('errorBoundary.title')}</span>
          </div>
          <p className="font-mono-code text-xs leading-relaxed text-[var(--ds-fg-2)] selectable break-all">
            {this.state.error.message || 'Unknown render error'}
          </p>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => this.setState({ error: null })}
          >
            <RotateCcw className="h-3.5 w-3.5" />
            {t('errorBoundary.reload')}
          </Button>
        </div>
      </div>
    );
  }
}

export const inputClass =
  'h-[34px] w-full rounded-md border border-[var(--ds-hairline-strong)] bg-[var(--ds-input)] px-3 text-sm text-[var(--ds-fg)] placeholder:text-[var(--ds-fg-3)] transition-[border-color,box-shadow] duration-150 focus:border-[var(--ds-accent)] focus:outline-none focus:ring-2 focus:ring-[var(--ds-accent)]/20';

export const selectClass =
  'h-[34px] w-full rounded-md border border-[var(--ds-hairline-strong)] bg-[var(--ds-input)] px-3 text-sm text-[var(--ds-fg)] transition-[border-color,box-shadow] duration-150 focus:border-[var(--ds-accent)] focus:outline-none focus:ring-2 focus:ring-[var(--ds-accent)]/20 cursor-pointer';

interface ParsedSelectOption {
  value: string;
  label: string;
  disabled?: boolean;
}

function collectSelectOptions(children: React.ReactNode): ParsedSelectOption[] {
  const opts: ParsedSelectOption[] = [];
  React.Children.forEach(children, (child) => {
    if (!React.isValidElement(child)) return;
    if (child.type === React.Fragment) {
      opts.push(...collectSelectOptions((child.props as { children?: React.ReactNode }).children));
      return;
    }
    if (child.type === 'option') {
      const p = child.props as { value?: string | number; disabled?: boolean; children?: React.ReactNode };
      const label = React.Children.toArray(p.children)
        .map((c) => (typeof c === 'string' || typeof c === 'number' ? String(c) : ''))
        .join('')
        .trim();
      const val = p.value !== undefined ? String(p.value) : label;
      opts.push({ value: val, label: label || val, disabled: p.disabled });
    }
  });
  return opts;
}

export function SelectField({
  value,
  onChange,
  disabled,
  className = '',
  children,
  'aria-label': ariaLabel,
}: React.SelectHTMLAttributes<HTMLSelectElement>) {
  const [open, setOpen] = React.useState(false);
  const wrapRef = React.useRef<HTMLDivElement | null>(null);
  const options = React.useMemo(() => collectSelectOptions(children), [children]);
  const currentVal = value !== undefined && value !== null ? String(value) : '';
  const selectedOpt = options.find((o) => o.value === currentVal) ?? options[0];

  React.useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  function handleSelect(nextValue: string) {
    setOpen(false);
    if (nextValue === currentVal || !onChange) return;
    const synthetic = {
      target: { value: nextValue },
      currentTarget: { value: nextValue },
    } as React.ChangeEvent<HTMLSelectElement>;
    onChange(synthetic);
  }

  return (
    <div ref={wrapRef} className="relative">
      <button
        type="button"
        disabled={disabled}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={ariaLabel}
        title={selectedOpt?.label}
        onClick={() => !disabled && setOpen((v) => !v)}
        className={`flex h-[34px] w-full items-center justify-between gap-2 rounded-md border border-[var(--ds-hairline-strong)] bg-[var(--ds-input)] px-3 text-left text-sm text-[var(--ds-fg)] transition-[border-color,box-shadow] duration-150 focus:border-[var(--ds-accent)] focus:outline-none focus:ring-2 focus:ring-[var(--ds-accent)]/20 disabled:opacity-50 cursor-pointer ${className}`}
      >
        <span className="min-w-0 flex-1 truncate">{selectedOpt?.label ?? ''}</span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)] transition-transform duration-150 ${
            open ? 'rotate-180' : ''
          }`}
        />
      </button>

      {open && options.length > 0 && (
        <div
          role="listbox"
          className="mac-glass shadow-[var(--ds-workspace-shadow)] animate-toast-in absolute left-0 right-0 z-50 mt-1 max-h-[240px] overflow-y-auto rounded-lg border border-[var(--ds-hairline-strong)] p-1"
        >
          {options.map((opt) => {
            const active = opt.value === currentVal;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={active}
                disabled={opt.disabled}
                onClick={() => handleSelect(opt.value)}
                className={`flex w-full items-center justify-between gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs transition-colors cursor-pointer disabled:opacity-45 ${
                  active
                    ? 'bg-[var(--ds-accent-soft)] font-medium text-[var(--ds-accent-text)]'
                    : 'text-[var(--ds-fg)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)]'
                }`}
              >
                <span className="truncate">{opt.label}</span>
                {active && <Check className="h-3.5 w-3.5 shrink-0" />}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
