// Copying to this computer's clipboard.

import { t } from "./l10n";
import { toast } from "./toast";

/**
 * Copies [text] to this computer's clipboard. A page served over plain http
 * (other than localhost) has no Clipboard API, so a hidden field's text is
 * copied there instead.
 */
export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Refused: the field below may still do.
  }
  const field = document.createElement("textarea");
  field.className = "offscreen";
  field.readOnly = true;
  field.setAttribute("aria-hidden", "true");
  field.tabIndex = -1;
  field.value = text;
  document.body.appendChild(field);
  field.select();
  let done = false;
  try {
    done = document.execCommand("copy");
  } catch {
    done = false;
  }
  field.remove();
  if (!done) toast(t("agent_web_copy_failed"));
  return done;
}
