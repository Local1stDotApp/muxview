// What a page reads from the server, kept for the visit: a page opened again
// shows what it read last at once, and reads again behind it, as the apps do.

import { useCallback, useEffect, useRef, useState } from "react";

const kept = new Map<string, unknown>();

export function keptValue<T>(key: string): T | undefined {
  return kept.get(key) as T | undefined;
}

export function keep<T>(key: string, value: T): void {
  kept.set(key, value);
}

export interface Resource<T> {
  data: T | undefined;
  error: unknown;
  /** Nothing to show yet. */
  loading: boolean;
  reload(): void;
}

/**
 * Reads [key] with [load]: what was kept shows at once, and is read again
 * unless [fresh] is false (a page that would otherwise redraw its rows under
 * a tap). A failure keeps what shows, with the reason in [error].
 */
export function useResource<T>(key: string | null, load: () => Promise<T>, fresh = true): Resource<T> {
  const [state, setState] = useState<{ key: string | null; data: T | undefined; error: unknown }>(() => ({
    key,
    data: key ? keptValue<T>(key) : undefined,
    error: null,
  }));
  const [round, setRound] = useState(0);
  const loader = useRef(load);
  loader.current = load;

  useEffect(() => {
    if (key === null) return;
    let live = true;
    const before = keptValue<T>(key);
    setState((current) => ({ key, data: current.key === key ? current.data ?? before : before, error: null }));
    if (before !== undefined && !fresh && round === 0) return;
    loader.current().then(
      (value) => {
        keep(key, value);
        if (live) setState({ key, data: value, error: null });
      },
      (error: unknown) => {
        if (live) setState((current) => ({ key, data: current.key === key ? current.data : undefined, error }));
      },
    );
    return () => {
      live = false;
    };
  }, [key, round, fresh]);

  const reload = useCallback(() => setRound((value) => value + 1), []);
  const data = state.key === key ? state.data : key ? keptValue<T>(key) : undefined;
  return { data, error: state.key === key ? state.error : null, loading: data === undefined && !(state.key === key && state.error), reload };
}
