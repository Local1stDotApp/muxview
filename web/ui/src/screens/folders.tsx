// Picks the folder a new session starts in: any folder on the host, or one
// made here, as the apps' folder picker does. A tap opens a folder, and
// Choose takes the one that is open.

import { useEffect, useRef, useState } from "react";
import { api, path as address } from "../core/api";
import { ltr, t } from "../core/l10n";
import { message } from "../core/toast";
import { FolderIcon, ArrowUpIcon, PlusIcon } from "../ui/icons";
import { Footnote, InlineLoading, NavRow } from "../ui/kit";
import { Sheet } from "../ui/overlays";

interface Listing {
  path: string;
  parent: string | null;
  homeFolder: string;
  folders: { name: string; path: string }[];
}

const nameOf = (path: string): string => path.split("/").pop() || "/";

export function FolderSheet({
  open,
  host,
  kind,
  start,
  onPick,
  onDismiss,
}: {
  open: boolean;
  host: string;
  kind: string;
  /** The folder it opens at. */
  start: string;
  onPick: (path: string) => void;
  onDismiss: () => void;
}) {
  const [at, setAt] = useState(start);
  const [listing, setListing] = useState<Listing | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  // The new folder's name while it is typed; null while folders are shown.
  const [name, setName] = useState<string | null>(null);
  const [making, setMaking] = useState(false);
  const rows = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const base = address("hosts", host, "agents", kind, "folders");

  useEffect(() => {
    if (!open) return;
    setAt(start);
    setName(null);
  }, [open, start]);

  useEffect(() => {
    if (!open) return;
    let live = true;
    setListing(null);
    setProblem(null);
    rows.current?.scrollTo(0, 0);
    api<Listing>("GET", `${base}?path=${encodeURIComponent(at)}`).then(
      (found) => {
        if (live) setListing(found);
      },
      (failure: unknown) => {
        if (live) setProblem(message(failure));
      },
    );
    return () => {
      live = false;
    };
  }, [open, at, base]);

  const naming = name !== null;
  useEffect(() => {
    if (naming) field.current?.focus();
  }, [naming]);

  const nameable = name !== null && name.trim() !== "" && !name.includes("/");
  // Makes the folder and opens it, where Choose takes it.
  const make = (): void => {
    if (!nameable || making) return;
    setMaking(true);
    setProblem(null);
    api<{ path: string }>("POST", base, { parent: at, name })
      .then(
        (made) => {
          setName(null);
          setAt(made.path);
        },
        (failure: unknown) => setProblem(message(failure)),
      )
      .finally(() => setMaking(false));
  };

  if (naming) {
    return (
      <Sheet
        open={open}
        title={t("agent_new_folder")}
        className="folder-sheet"
        onDismiss={onDismiss}
        actions={[
          {
            label: t("agent_cancel"),
            disabled: making,
            act: () => {
              setName(null);
              setProblem(null);
            },
          },
          { label: t("agent_create"), primary: true, busy: making, disabled: making || !nameable, act: make },
        ]}
      >
        <p className="folder-path">{ltr(at)}</p>
        <input
          ref={field}
          className="field"
          type="text"
          autoComplete="off"
          autoCapitalize="off"
          spellCheck={false}
          dir="auto"
          aria-label={t("agent_name")}
          placeholder={t("agent_name")}
          disabled={making}
          value={name}
          onChange={(event) => setName(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
            event.preventDefault();
            make();
          }}
        />
        {problem ? <Footnote bad>{problem}</Footnote> : null}
      </Sheet>
    );
  }

  const parent = at === "/" ? null : at.slice(0, at.lastIndexOf("/")) || "/";
  return (
    <Sheet
      open={open}
      title={nameOf(at)}
      className="folder-sheet"
      onDismiss={onDismiss}
      actions={[
        { label: t("agent_cancel"), act: onDismiss },
        // A folder that can't be read can't be started in.
        { label: t("agent_choose"), primary: true, disabled: problem !== null, act: () => onPick(at) },
      ]}
    >
      <p className="folder-path">{ltr(at)}</p>
      <div ref={rows} className="group-rows folder-rows">
        {parent ? <NavRow leading={<ArrowUpIcon />} title={t("agent_parent_folder")} disclosure={false} onClick={() => setAt(parent)} /> : null}
        {problem ? null : <NavRow leading={<PlusIcon />} title={t("agent_new_folder")} disclosure={false} onClick={() => setName("")} />}
        {problem ? (
          <div className="row row-static">
            <span className="row-text">
              <span className="row-detail bad">{problem}</span>
            </span>
          </div>
        ) : !listing ? (
          <InlineLoading label={t("agent_loading")} />
        ) : listing.folders.length === 0 ? (
          <div className="row row-static row-empty">{t("agent_no_folders")}</div>
        ) : (
          listing.folders.map((folder) => <NavRow key={folder.path} leading={<FolderIcon />} title={<bdi>{folder.name}</bdi>} onClick={() => setAt(folder.path)} />)
        )}
      </div>
    </Sheet>
  );
}
