/** True inside the Tauri desktop shell; false in the browser preview. */
export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/** Browser preview only: in-page stand-in for Tauri events. */
export const previewBus = new EventTarget();
