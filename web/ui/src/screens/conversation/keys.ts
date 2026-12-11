// Which row is which when the stream sends a conversation whole again, so
// React keeps each row that was drawn already, opened or not.

import type { Item } from "../../core/api";

/**
 * Keys for [items], the whole conversation as the stream sends it again:
 * each row that was among [before] keeps its key, matched by what it holds
 * and in order; a row that changed in place (a run that went on while the
 * page was away) keeps the key of the row after the one it follows; a new
 * row gets a fresh one.
 */
export function keysFor(before: readonly Item[], keys: readonly number[], items: readonly Item[], fresh: () => number): number[] {
  const waiting = new Map<string, number[]>();
  before.forEach((item, index) => {
    const text = JSON.stringify(item);
    const list = waiting.get(text);
    if (list) list.push(index);
    else waiting.set(text, [index]);
  });
  const used = new Set<number>();
  const was = items.map((item) => {
    const index = waiting.get(JSON.stringify(item))?.shift();
    if (index === undefined) return null;
    used.add(index);
    return index;
  });
  for (let index = 1; index < items.length; index++) {
    const after = was[index - 1];
    if (was[index] !== null || after === null || after + 1 >= before.length || used.has(after + 1)) continue;
    was[index] = after + 1;
    used.add(after + 1);
  }
  return was.map((index) => (index === null ? fresh() : keys[index]));
}
