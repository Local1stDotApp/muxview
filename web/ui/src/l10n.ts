// The page's words, from spec/l10n/strings.json: those it shares with the
// apps and its own (agent_web_…), in the first of the browser's languages
// that Muxview has, English otherwise.

/** The languages of strings.json, as build.mjs writes them to l10n/. */
export const LOCALES = ["en", "ar", "de", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pl", "pt-BR", "ru", "tr", "vi", "zh-Hans", "zh-Hant"];

let strings: Record<string, string> = {};
let plurals: Record<string, Record<string, string>> = {};
let rules = new Intl.PluralRules("en");
let formats = "en";

/** The page's language for one language tag: Chinese by its script or region, any Portuguese as Brazil's, Indonesian also under its old code `in`. */
function matching(tag: string): string | null {
  const [language = "", ...rest] = tag.toLowerCase().split(/[-_]/);
  if (language === "zh") return rest.some((part) => part === "hant" || part === "tw" || part === "hk" || part === "mo") ? "zh-Hant" : "zh-Hans";
  if (language === "pt") return "pt-BR";
  if (language === "in") return "id";
  return LOCALES.find((locale) => locale === language) ?? null;
}

/** The first of [wanted] (language tags, in the browser's order) that the page has; English if none. */
export function pickLocale(wanted: readonly string[]): string {
  for (const tag of wanted) {
    const found = matching(tag);
    if (found) return found;
  }
  return "en";
}

/** Dates and times follow the browser's own tag for the page's language (en-GB's clock for English), else the language. */
export function dateLocale(): string {
  return formats;
}

async function table(locale: string): Promise<{ strings?: Record<string, string>; plurals?: Record<string, Record<string, string>> }> {
  const response = await fetch(`l10n/${locale}.json`, { credentials: "same-origin" });
  if (!response.ok) throw new Error(String(response.status));
  return response.json();
}

/** Loads the strings before the first screen shows, and sets the page's language and direction. */
export async function loadStrings(wanted: readonly string[] = navigator.languages?.length ? navigator.languages : [navigator.language]): Promise<void> {
  let locale = pickLocale(wanted);
  let loaded = await table(locale).catch(() => null);
  // A language that can't be read falls back to English; without either, a key shows as itself.
  if (!loaded && locale !== "en") {
    locale = "en";
    loaded = await table(locale).catch(() => null);
  }
  strings = loaded?.strings ?? {};
  plurals = loaded?.plurals ?? {};
  rules = new Intl.PluralRules(locale);
  formats = wanted.find((tag) => matching(tag) === locale) ?? locale;
  try {
    new Intl.DateTimeFormat(formats);
  } catch {
    formats = locale;
  }
  document.documentElement.lang = locale;
  document.documentElement.dir = locale === "ar" ? "rtl" : "ltr";
}

/** Whether the page reads right to left (Arabic). */
export function rtl(): boolean {
  return document.documentElement.dir === "rtl";
}

/** A path among the words of a right-to-left page, kept left to right in one piece: "~/.claude" would otherwise show as "claude/.~". */
export function ltr(text: string): string {
  return rtl() ? `⁦${text}⁩` : text;
}

function fill(text: string, args: (string | number)[]): string {
  let next = 0;
  return text
    .replace(/\{app\}/g, "Muxview")
    .replace(/%(?:(\d+)\$)?[@d]/g, (_, position: string | undefined) => String(args[position ? Number(position) - 1 : next++] ?? ""));
}

/** A string with its %@, %1$@ and %d filled in. */
export function t(key: string, ...args: (string | number)[]): string {
  return fill(strings[key] ?? key, args);
}

/** A plural, in the form the language's rules pick for [count]; %d is the count, then [args]. */
export function tn(key: string, count: number, ...args: (string | number)[]): string {
  const forms = plurals[key];
  const text = forms ? forms[rules.select(count)] ?? forms.other : key;
  return fill(text ?? key, [count, ...args]);
}
