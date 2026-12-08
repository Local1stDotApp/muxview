// When something happened, in the page's language, as the apps word it.

import { dateLocale } from "./l10n";

/**
 * When something last happened, in the page's language: now, minutes ago, the time today, yesterday's time, or the date.
 * On its own it starts as a label does ("Yesterday 10:05", "Vor 5 Minuten"); [inSentence] keeps the words as the
 * language writes them mid-sentence, as Android's DateUtils gives them: lowercasing them would also lower a German noun.
 */
export function relativeTime(seconds: number, inSentence = false): string {
  const text = when(seconds * 1000);
  return inSentence ? text : text.charAt(0).toLocaleUpperCase(dateLocale()) + text.slice(1);
}

function when(ms: number): string {
  const diff = Date.now() - ms;
  const minute = 60_000;
  const words = new Intl.RelativeTimeFormat(dateLocale(), { numeric: "auto" });
  if (diff < minute) return words.format(0, "second");
  if (diff < 60 * minute) return words.format(-Math.floor(diff / minute), "minute");
  const date = new Date(ms);
  const today = new Date();
  if (date.toDateString() === today.toDateString()) return clock(ms);
  const yesterday = new Date(today.getTime() - 86_400_000);
  if (date.toDateString() === yesterday.toDateString()) return `${words.format(-1, "day")} ${clock(ms)}`;
  return date.toLocaleDateString(dateLocale(), { month: "short", day: "numeric", year: date.getFullYear() === today.getFullYear() ? undefined : "numeric" });
}

export function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString(dateLocale(), { hour: "numeric", minute: "2-digit" });
}

/** A day's heading in the session list, as the apps word it: Today, Yesterday, or the date. */
export function dayTitle(seconds: number): string {
  const date = new Date(seconds * 1000);
  const start = (day: Date): number => new Date(day.getFullYear(), day.getMonth(), day.getDate()).getTime();
  const days = Math.round((start(new Date()) - start(date)) / 86_400_000);
  if (days === 0 || days === 1) {
    const words = new Intl.RelativeTimeFormat(dateLocale(), { numeric: "auto" }).format(-days, "day");
    return words.charAt(0).toLocaleUpperCase(dateLocale()) + words.slice(1);
  }
  return date.toLocaleDateString(dateLocale(), { dateStyle: "medium" });
}
