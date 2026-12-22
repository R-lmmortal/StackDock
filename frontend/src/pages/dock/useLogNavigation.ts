import React from 'react';
import type { LogEntry } from '../../api';
import { countNew, matchIndex } from './layout';

type Filters = { active: boolean; service?: string; levelFilter: string; logSearch: string };

function useFocusMode(active: boolean) {
  const [focused, setFocused] = React.useState(false);
  const input = React.useRef<HTMLInputElement>(null);
  React.useEffect(() => {
    if (!active) {
      setFocused(false);
      return;
    }
    function handleKey(e: KeyboardEvent) {
      if (e.defaultPrevented || e.isComposing || document.querySelector('[aria-modal="true"]'))
        return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        input.current?.select();
      }
      if (e.key === 'Escape') setFocused(false);
    }
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [active]);
  return { focused: active && focused, toggleFocus: () => setFocused((v) => !v), input };
}

export function useLogNavigation(lines: LogEntry[], filters: Filters) {
  const { active, service, levelFilter, logSearch } = filters;
  const [pausedAt, setPausedAt] = React.useState<number | null>(null);
  const [target, setTarget] = React.useState<number | null>(null);
  const [jumps, setJumps] = React.useState(0);
  const [jumpTo, jump] = React.useState<number | null>(null);
  const empty = !lines.length;
  const focus = useFocusMode(active && !!service);
  React.useLayoutEffect(() => {
    setTarget(null);
    setPausedAt(null);
  }, [active, service, logSearch, levelFilter, empty]);

  React.useLayoutEffect(() => {
    if (jumpTo === null) return;
    jump(null);
    if (!active || !lines.some((line) => line.seq === jumpTo)) return;
    setPausedAt(lines.at(-1)?.seq ?? null);
    setTarget(jumpTo);
    setJumps((n) => n + 1);
  }, [active, jumpTo, lines]);

  function setFollow(follow: boolean) {
    if (follow) setTarget(null);
    const last = lines.at(-1)?.seq ?? null;
    setPausedAt((previous) => (follow ? null : (previous ?? last)));
  }

  function step(direction: 1 | -1) {
    if (empty) return;
    setFollow(false);
    setTarget(lines[matchIndex(lines, target, direction)].seq);
  }

  const index = matchIndex(lines, target);
  return {
    ...focus,
    jump,
    follow: pausedAt === null,
    setFollow,
    step,
    index,
    jumps,
    targetSeq: target === null ? undefined : lines[index]?.seq,
    unread: countNew(lines, pausedAt),
  };
}
