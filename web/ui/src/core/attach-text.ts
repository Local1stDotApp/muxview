// The words side of adding files to a message, as the apps add them
// (AgentAttachments): where a file's reference goes in the text, what an
// image without a name is called, and whether a paste is files or words.

/** As in the apps: each file is read into memory before it goes up. */
export const MAX_BYTES = 32 * 1024 * 1024;
/** As many as the server takes at once. */
export const MAX_FILES = 10;

/**
 * [reference] put between `start` and `end` of [text], set apart from the
 * words around it; and the caret past the space after it, as a completion
 * leaves it, so the next word typed is not taken for part of the path.
 */
export function inserting(reference: string, text: string, start = text.length, end = start): [string, number] {
  const from = Math.max(0, Math.min(start, text.length));
  const to = Math.max(from, Math.min(end, text.length));
  const before = text.slice(0, from);
  const after = text.slice(to);
  const lead = before === "" || /\s$/.test(before) ? "" : " ";
  const trail = /^\s/.test(after) ? "" : " ";
  const inserted = lead + reference + trail;
  // A space (or line break) already after it: the caret steps over that one.
  return [before + inserted + after, before.length + inserted.length + (trail === "" ? 1 : 0)];
}

/** A name for an image that came without one, as iOS names them: IMG_20261208-142233.png. */
export function imageName(type: string, sequence: number, date = new Date()): string {
  const two = (n: number): string => String(n).padStart(2, "0");
  const stamp = `${date.getFullYear()}${two(date.getMonth() + 1)}${two(date.getDate())}-${two(date.getHours())}${two(date.getMinutes())}${two(date.getSeconds())}`;
  const subtype = (type.split("/")[1] ?? "").split(/[+;]/)[0].replace(/[^a-z0-9]/gi, "").toLowerCase();
  const ext = subtype === "jpeg" ? "jpg" : subtype || "png";
  return sequence <= 1 ? `IMG_${stamp}.${ext}` : `IMG_${stamp}-${sequence}.${ext}`;
}

/**
 * Whether a paste is files rather than words. As in the apps, an image wins
 * over the text that often comes with it (a copied web image carries its
 * address); other files only when the text is nothing but their names, as a
 * file copied in Finder brings.
 */
export function pastesFiles(files: { name: string; type: string }[], text: string): boolean {
  if (files.length === 0) return false;
  if (files.some((file) => file.type.startsWith("image/"))) return true;
  return text.split(/\r\n|\r|\n/).every((line) => !line.trim() || files.some((file) => file.name === line.trim()));
}
