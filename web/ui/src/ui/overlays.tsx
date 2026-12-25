// Dialogs, menus and toasts, on React Aria: focus stays inside an open one,
// Esc closes it, and the screen reader hears what it is.

import { useSyncExternalStore } from "react";
import type { ComponentProps, ReactNode } from "react";
import { Button as AriaButton, Dialog, Heading, Menu, MenuItem, MenuTrigger, Modal, ModalOverlay, Popover, Separator } from "react-aria-components";
import type { Placement, PopoverProps } from "react-aria-components";
import { currentToasts, subscribeToasts } from "../core/toast";
import { CheckIcon, ChevronIcon } from "./icons";
import { Spinner } from "./kit";

export interface SheetAction {
  label: string;
  primary?: boolean;
  danger?: boolean;
  busy?: boolean;
  disabled?: boolean;
  act?: () => void;
}

/**
 * A dialog: a sheet from the foot of a phone's screen, a card in the middle
 * of a wider one. Esc and a tap outside do what [onDismiss] does, if it is
 * [dismissible]; a question that must be answered isn't.
 */
export function Sheet({
  open,
  title,
  label,
  children,
  actions,
  dismissible = true,
  onDismiss,
  className,
}: {
  open: boolean;
  title?: string | null;
  /** The dialog's name for a screen reader, when it has no title. */
  label?: string;
  children?: ReactNode;
  actions: SheetAction[];
  dismissible?: boolean;
  onDismiss?: () => void;
  className?: string;
}) {
  return (
    <ModalOverlay
      className="sheet-overlay"
      isOpen={open}
      isDismissable={dismissible}
      isKeyboardDismissDisabled={!dismissible}
      onOpenChange={(next) => {
        if (!next) onDismiss?.();
      }}
    >
      <Modal className={className ? `sheet ${className}` : "sheet"}>
        <Dialog className="sheet-dialog" aria-label={title ? undefined : label}>
          {title ? (
            <Heading slot="title" className="sheet-title">
              {title}
            </Heading>
          ) : null}
          {children ? <div className="sheet-body">{children}</div> : null}
          {actions.length > 0 ? (
            <div className={actions.length > 2 ? "sheet-actions stacked" : "sheet-actions"}>
              {actions.map((action, index) => (
                <button
                  key={index}
                  type="button"
                  className={["btn", "btn-lg", action.primary ? "btn-primary" : action.danger ? "btn-danger-plain" : "btn-plain", action.busy ? "is-busy" : ""].filter(Boolean).join(" ")}
                  disabled={action.disabled}
                  aria-busy={action.busy || undefined}
                  onClick={() => action.act?.()}
                >
                  <span className="btn-label">{action.label}</span>
                  {action.busy ? <Spinner size={16} className="btn-spinner" /> : null}
                </button>
              ))}
            </div>
          ) : null}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/**
 * A popover at its button. It opens in a layer that keeps its place in the
 * window: in the page, it would ride up with a conversation that grows.
 */
export function Popup({ className, ...props }: Omit<PopoverProps, "className"> & { className?: string }) {
  return <Popover {...props} className={className ? `popover ${className}` : "popover"} containerPadding={10} UNSTABLE_portalContainer={document.getElementById("menus") ?? undefined} />;
}

export interface MenuRow {
  title: string;
  detail?: string | null;
  value?: string | null;
  /** A choice: true for the one picked, false for the others; undefined for an action. */
  checked?: boolean;
  disabled?: boolean;
  /** Opens a page of its own. */
  more?: boolean;
  /** Keeps the menu open: it shows another page. */
  stays?: boolean;
  /** The Back row of a page of its own. */
  back?: boolean;
  act: () => void;
}

/**
 * A menu under a button. [trigger] is what the button shows; the button
 * spins while [busy], and the menu opens and closes as [open] says.
 */
export function MenuButton({
  label,
  trigger,
  rows,
  open,
  onOpenChange,
  busy = false,
  placement = "bottom end",
  header,
  className,
  triggerClassName,
  isDisabled,
}: {
  label: string;
  trigger: ReactNode;
  rows: (MenuRow | "divider")[];
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  busy?: boolean;
  placement?: Placement;
  /** Words over the rows, as the paperclip says what it does. */
  header?: ReactNode;
  className?: string;
  triggerClassName?: string;
  isDisabled?: boolean;
}) {
  const choices = rows.some((row) => row !== "divider" && row.checked !== undefined);
  // Each page is a menu of its own: the focus starts at its checked row or its
  // first, not at the row that stands where the one picked before stood.
  const first = rows.find((row) => row !== "divider");
  return (
    <MenuTrigger isOpen={open} onOpenChange={onOpenChange}>
      <AriaButton className={triggerClassName ?? "icon-btn icon-btn-plain"} aria-label={label} isDisabled={isDisabled} aria-busy={busy || undefined}>
        {busy ? <Spinner size={18} /> : trigger}
      </AriaButton>
      <Popup className={className} placement={placement} offset={6}>
        {header ? <div className="menu-header">{header}</div> : null}
        <Menu key={first?.back ? rows.length : "first"} className="menu" aria-label={label} onAction={(key) => {
          const row = rows[Number(key)];
          if (row && row !== "divider" && !row.disabled) row.act();
        }}>
          {rows.map((row, index) =>
            row === "divider" ? (
              <Separator key={`d${index}`} className="menu-divider" />
            ) : (
              <MenuItem
                key={index}
                id={index}
                textValue={row.title}
                isDisabled={row.disabled}
                shouldCloseOnSelect={!row.stays}
                // The check only shows which choice is on: this says it to a screen reader.
                render={row.checked === undefined ? undefined : (props) => <div {...(props as ComponentProps<"div">)} role="menuitemcheckbox" aria-checked={row.checked} />}
                className={["menu-item", row.back ? "menu-back" : "", choices ? "has-check" : ""].filter(Boolean).join(" ")}
              >
                {choices ? (
                  <span className="menu-check" aria-hidden="true">
                    {row.checked ? <CheckIcon /> : null}
                  </span>
                ) : null}
                {row.back ? (
                  <span className="menu-back-icon" aria-hidden="true">
                    <ChevronIcon />
                  </span>
                ) : null}
                <span className="menu-text">
                  <span className="menu-title">{row.title}</span>
                  {row.detail ? <span className="menu-detail">{row.detail}</span> : null}
                </span>
                {row.value ? <span className="menu-value">{row.value}</span> : null}
                {row.more ? (
                  <span className="menu-more" aria-hidden="true">
                    <ChevronIcon />
                  </span>
                ) : null}
              </MenuItem>
            ),
          )}
        </Menu>
      </Popup>
    </MenuTrigger>
  );
}

/** Short messages over the page that go by themselves. */
export function Toaster() {
  const toasts = useSyncExternalStore(subscribeToasts, currentToasts);
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((shown) => (
        <div key={shown.id} className={shown.leaving ? "toast leaving" : "toast"}>
          {shown.message}
        </div>
      ))}
    </div>
  );
}
