// Short messages over the page that go by themselves: every failed tap ends
// with one. A store the page's Toaster draws.

export interface Toast { id: number; message: string; leaving: boolean }

let toasts: Toast[] = [];
let next = 1;
const listeners = new Set<() => void>();

function emit(): void {
  listeners.forEach((listener) => listener());
}

export function toast(message: string): void {
  const id = next++;
  toasts = [...toasts.slice(-2), { id, message, leaving: false }];
  emit();
  window.setTimeout(() => {
    toasts = toasts.map((shown) => (shown.id === id ? { ...shown, leaving: true } : shown));
    emit();
  }, 4200);
  window.setTimeout(() => {
    toasts = toasts.filter((shown) => shown.id !== id);
    emit();
  }, 4600);
}

/** A message about the screen before goes with it. */
export function clearToasts(): void {
  if (toasts.length === 0) return;
  toasts = [];
  emit();
}

export function subscribeToasts(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export const currentToasts = (): Toast[] => toasts;

/** What went wrong, as words. */
export const message = (error: unknown): string => (error instanceof Error ? error.message : String(error));
