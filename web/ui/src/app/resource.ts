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
  /** Reading again, with what was read before still shown. */
  refreshing: boolean;
  reload(): void;
  /** What the page changed itself, shown and kept. */
  set(value: T): void;
}

/**
 * Reads [key] with [load]: what was kept shows at once, and is read again
 * unless [fresh] is false (a page that would otherwise redraw its rows under
 * a tap). A failure keeps what shows, with the reason in [error].
 */
export function useResource<T>(key: string | null, load: () => Promise<T>, fresh = true): Resource<T> {
  const [state, setState] = useState<{ key: string | null; data: T | undefined; error: unknown; refreshing: boolean }>(() => ({
    key,
    data: key ? keptValue<T>(key) : undefined,
    error: null,
    refreshing: false,
  }));
  const [round, setRound] = useState(0);
  const loader = useRef(load);
  loader.current = load;

  useEffect(() => {
    if (key === null) return;
    let live = true;
    const before = keptValue<T>(key);
    setState((current) => ({ key, data: current.key === key ? current.data ?? before : before, error: null, refreshing: true }));
    if (before !== undefined && !fresh && round === 0) {
      setState({ key, data: before, error: null, refreshing: false });
      return;
    }
    loader.current().then(
      (value) => {
        keep(key, value);
        if (live) setState({ key, data: value, error: null, refreshing: false });
      },
      (error: unknown) => {
        if (live) setState((current) => ({ key, data: current.key === key ? current.data : undefined, error, refreshing: false }));
      },
    );
    return () => {
      live = false;
    };
  }, [key, round, fresh]);

  const reload = useCallback(() => setRound((value) => value + 1), []);
  const set = useCallback(
    (value: T) => {
      if (key) keep(key, value);
      setState((current) => ({ ...current, data: value }));
    },
    [key],
  );
  const data = state.key === key ? state.data : key ? keptValue<T>(key) : undefined;
  return { data, error: state.key === key ? state.error : null, loading: data === undefined && !(state.key === key && state.error), refreshing: state.refreshing, reload, set };
}
