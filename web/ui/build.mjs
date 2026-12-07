// Bundles the page into dist/, which the server's build puts in its jar,
// with the strings it shares with the apps (spec/l10n/strings.json) as one
// file per language in dist/l10n/.
import { build } from "esbuild";
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";

rmSync("dist", { recursive: true, force: true });
mkdirSync("dist/l10n", { recursive: true });
const shared = JSON.parse(readFileSync(new URL("../../spec/l10n/strings.json", import.meta.url), "utf8"));
for (const locale of shared.locales) {
  const strings = {};
  for (const [key, texts] of Object.entries(shared.strings)) strings[key] = texts[locale] ?? texts.en;
  const plurals = {};
  for (const [key, forms] of Object.entries(shared.plurals)) {
    plurals[key] = Object.fromEntries(Object.entries(forms).map(([quantity, texts]) => [quantity, texts[locale] ?? texts.en]));
  }
  writeFileSync(`dist/l10n/${locale}.json`, JSON.stringify({ strings, plurals }));
}
await build({
  entryPoints: ["src/main.ts"],
  bundle: true,
  minify: true,
  sourcemap: false,
  target: "es2022",
  outfile: "dist/app.js",
});
copyFileSync("src/index.html", "dist/index.html");
copyFileSync("src/style.css", "dist/style.css");
