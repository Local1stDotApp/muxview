// The words the page shares with the apps, from spec/l10n/strings.json. The
// page is in English for now: its own words are not in that file yet.

let strings: Record<string, string> = {};
let plurals: Record<string, Record<string, string>> = {};

/** Loads the strings before the first screen shows; without them a key shows as itself. */
export async function loadStrings(): Promise<void> {
  try {
    const response = await fetch("l10n/en.json", { credentials: "same-origin" });
    const table = await response.json();
    strings = table.strings ?? {};
    plurals = table.plurals ?? {};
  } catch {
    // The page still works; its own words are English anyway.
  }
}

function fill(text: string, args: (string | number)[]): string {
  let next = 0;
  return text
    .replace(/\{app\}/g, "Muxview")
    .replace(/%(?:(\d+)\$)?[@d]/g, (_, position: string | undefined) => String(args[position ? Number(position) - 1 : next++] ?? ""));
}

/** A shared string with its %@, %1$@ and %d filled in. */
export function t(key: string, ...args: (string | number)[]): string {
  return fill(strings[key] ?? key, args);
}

/** A shared plural, by English's rule for now. */
export function tn(key: string, count: number, ...args: (string | number)[]): string {
  const forms = plurals[key];
  const text = forms ? (count === 1 ? forms.one ?? forms.other : forms.other) : key;
  return fill(text ?? key, [count, ...args]);
}
