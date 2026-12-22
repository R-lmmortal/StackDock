/** Toast queue: a success message replaces the previous one, errors stay until closed. */
import React from 'react';

export interface ToastAction {
  label: string;
  run: () => void;
}

export interface ToastState {
  id: number;
  msg: string;
  tone: 'ok' | 'error';
  /** Identifies what the message is about, so that it can be replaced or withdrawn. */
  topic?: string;
  action?: ToastAction;
}

export type ShowToast = (
  msg: string,
  tone?: 'ok' | 'error',
  options?: Pick<ToastState, 'topic' | 'action'>,
) => void;

const OK_TIMEOUT_MS = 3200;

/** Adds a toast, dropping the ones it replaces. */
export function pushToast(list: ToastState[], next: ToastState): ToastState[] {
  const kept = list.filter((item) =>
    next.tone === 'ok'
      ? item.tone !== 'ok'
      : next.topic
        ? item.topic !== next.topic
        : item.msg !== next.msg || item.topic !== undefined,
  );
  return [...kept, next];
}

export function useToasts() {
  const [toasts, setToasts] = React.useState<ToastState[]>([]);
  const nextId = React.useRef(1);

  const closeToast = React.useCallback(
    (id: number) => setToasts((list) => list.filter((item) => item.id !== id)),
    [],
  );
  const closeTopic = React.useCallback(
    (topic: string) =>
      setToasts((list) =>
        list.some((item) => item.topic === topic)
          ? list.filter((item) => item.topic !== topic)
          : list,
      ),
    [],
  );
  const showToast = React.useCallback<ShowToast>(
    (msg, tone = 'ok', options) => {
      const id = nextId.current++;
      setToasts((list) => pushToast(list, { id, msg, tone, ...options }));
      if (tone === 'ok') window.setTimeout(() => closeToast(id), OK_TIMEOUT_MS);
    },
    [closeToast],
  );
  return { toasts, showToast, closeToast, closeTopic };
}
