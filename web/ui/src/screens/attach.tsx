// Files for a message, as the apps add them (AgentAttachments): chosen with
// the paperclip, pasted into the box or dropped on the page. The agent runs
// on the host and can't see this computer's files, so each one goes to the
// host's /tmp, and what names it goes into the message at the caret, where
// the person sees it before sending.

import { useCallback, useEffect, useRef, useState } from "react";
import type { ClipboardEvent as ReactClipboardEvent, ReactNode, RefObject } from "react";
import { api, path } from "../core/api";
import { imageName, inserting, MAX_BYTES, MAX_FILES, pastesFiles } from "../core/attach-text";
import { t, tn } from "../core/l10n";
import { message, toast } from "../core/toast";
import { MenuButton } from "../ui/overlays";
import type { MenuRow } from "../ui/overlays";
import { PaperclipIcon } from "../ui/icons";

export interface Attachments {
  uploading: boolean;
  /** A file is dragged over the page, and can be added. */
  dragging: boolean;
  onPaste(event: ReactClipboardEvent<HTMLTextAreaElement>): void;
  /** The paperclip and its file chooser. */
  button: ReactNode;
}

export function useAttachments({
  hostId,
  kind,
  field,
  ready,
  inserted,
  placement = "top start",
}: {
  hostId: string;
  kind: string;
  field: RefObject<HTMLTextAreaElement | null>;
  /** Whether files can be added now: the box shows. */
  ready: () => boolean;
  /** The box's text changed from here. */
  inserted: () => void;
  placement?: "top start" | "bottom start";
}): Attachments {
  const [uploading, setUploading] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [open, setOpen] = useState(false);
  const busy = useRef(false);
  const alive = useRef(true);
  const chooser = useRef<HTMLInputElement>(null);
  const isReady = useRef(ready);
  isReady.current = ready;
  const onInserted = useRef(inserted);
  onInserted.current = inserted;

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  /** At the caret as it is now: what was typed while the files went up stays. */
  const insert = useCallback(
    (references: string) => {
      const box = field.current;
      if (!box) return;
      const [text, caret] = inserting(references, box.value, box.selectionStart ?? box.value.length, box.selectionEnd ?? box.value.length);
      box.value = text;
      box.setSelectionRange(caret, caret);
      onInserted.current();
      // On a phone the keyboard stays down until the person taps the box.
      if (window.matchMedia("(hover: hover) and (pointer: fine)").matches) box.focus();
    },
    [field],
  );

  const upload = useCallback(
    async (files: File[]) => {
      if (files.length === 0 || !alive.current) return;
      if (busy.current) return toast(t("agent_terminal_paste_busy"));
      if (files.length > MAX_FILES) return toast(`${t("agent_terminal_paste_failed")}\n${tn("agent_web_files_at_a_time", MAX_FILES)}`);
      const large = files.find((file) => file.size > MAX_BYTES);
      if (large) return toast(t("agent_terminal_paste_too_large", large.name || t("agent_web_file"), MAX_BYTES / (1024 * 1024)));
      const form = new FormData();
      files.forEach((file, index) => form.append("file", file, file.name || imageName(file.type, index + 1)));
      busy.current = true;
      setUploading(true);
      try {
        const reply = await api<{ references: string[] }>("POST", path("hosts", hostId, "agents", kind, "attachments"), form);
        if (alive.current) insert(reply.references.join(" "));
      } catch (error) {
        if (alive.current) toast(`${t("agent_terminal_paste_failed")}\n${message(error)}`);
      } finally {
        busy.current = false;
        if (alive.current) setUploading(false);
      }
    },
    [hostId, kind, insert],
  );

  const pasteFromClipboard = useCallback(async () => {
    const files: File[] = [];
    try {
      for (const item of await navigator.clipboard.read()) {
        const type = item.types.find((candidate) => !candidate.startsWith("text/"));
        if (!type) continue;
        const blob = await item.getType(type);
        files.push(new File([blob], imageName(type, files.length + 1), { type }));
      }
    } catch (error) {
      return toast(`${t("agent_terminal_paste_failed")}\n${message(error)}`);
    }
    if (files.length === 0) return toast(t("agent_terminal_paste_failed"));
    await upload(files);
  }, [upload]);

  // ---- Dropped on the page ----

  useEffect(() => {
    let depth = 0;
    const carriesFiles = (event: DragEvent): boolean => Array.from(event.dataTransfer?.types ?? []).includes("Files");
    const onDragEnter = (event: DragEvent): void => {
      if (!carriesFiles(event)) return;
      depth += 1;
      setDragging(isReady.current());
    };
    const onDragOver = (event: DragEvent): void => {
      if (!carriesFiles(event)) return;
      // Taken here even where it can't be added: the browser would open the file in place of the page.
      event.preventDefault();
      if (event.dataTransfer) event.dataTransfer.dropEffect = isReady.current() ? "copy" : "none";
    };
    const onDragLeave = (event: DragEvent): void => {
      if (!carriesFiles(event)) return;
      depth = Math.max(0, depth - 1);
      if (depth === 0) setDragging(false);
    };
    const onDrop = (event: DragEvent): void => {
      if (!carriesFiles(event)) return;
      event.preventDefault();
      depth = 0;
      setDragging(false);
      if (isReady.current()) void upload(Array.from(event.dataTransfer?.files ?? []));
    };
    window.addEventListener("dragenter", onDragEnter);
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("dragleave", onDragLeave);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("dragenter", onDragEnter);
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("dragleave", onDragLeave);
      window.removeEventListener("drop", onDrop);
    };
  }, [upload]);

  const onPaste = useCallback(
    (event: ReactClipboardEvent<HTMLTextAreaElement>) => {
      const data = event.clipboardData;
      if (!data) return;
      const files = Array.from(data.files);
      if (!pastesFiles(files, data.getData("text/plain"))) return;
      event.preventDefault();
      void upload(files);
    },
    [upload],
  );

  // The paperclip's menu, as in the apps: what it does, then the ways to add.
  const rows: MenuRow[] = [];
  // Reading the clipboard takes a secure page (https or localhost); without one, paste into the box.
  if (typeof navigator.clipboard?.read === "function") rows.push({ title: t("agent_terminal_attach_paste"), act: () => void pasteFromClipboard() });
  rows.push({ title: t("agent_terminal_attach_files"), act: () => chooser.current?.click() });

  const label = t("agent_terminal_attach");
  const button = (
    <>
      <MenuButton
        label={label}
        trigger={<PaperclipIcon />}
        rows={rows}
        busy={uploading}
        open={open}
        onOpenChange={(next) => {
          if (next && busy.current) return toast(t("agent_terminal_paste_busy"));
          setOpen(next);
        }}
        placement={placement}
        header={t("agent_terminal_attach_hint")}
        className="attach-menu"
        triggerClassName="icon-btn icon-btn-plain attach-btn"
      />
      <input
        ref={chooser}
        type="file"
        multiple
        hidden
        tabIndex={-1}
        onChange={(event) => {
          const files = Array.from(event.target.files ?? []);
          // The same file can be chosen again.
          event.target.value = "";
          void upload(files);
        }}
      />
    </>
  );

  return { uploading, dragging, onPaste, button };
}

/** Over the page while files are dragged over it. */
export function DropOverlay({ shown }: { shown: boolean }) {
  if (!shown) return null;
  return (
    <div className="drop-overlay" aria-hidden="true">
      <div className="drop-card">
        <PaperclipIcon size={28} />
        <div className="drop-title">{t("agent_terminal_attach")}</div>
        <div className="drop-hint">{t("agent_terminal_attach_hint")}</div>
      </div>
    </div>
  );
}
