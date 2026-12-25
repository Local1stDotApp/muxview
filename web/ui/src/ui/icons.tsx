// The page's icons, drawn here as SVG: nothing is loaded from elsewhere.
// Strokes take the text colour; a `flip` icon mirrors on a right-to-left page.

import type { ReactNode, SVGProps } from "react";

type IconProps = SVGProps<SVGSVGElement> & { size?: number };

function Icon({ size = 22, children, className, ...rest }: IconProps & { children: ReactNode }) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={2}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      className={className ? `icon ${className}` : "icon"}
      {...rest}
    >
      {children}
    </svg>
  );
}

export const BackIcon = (p: IconProps) => (
  <Icon {...p} className="flip" strokeWidth={2.4}>
    <path d="M15 5l-7 7 7 7" />
  </Icon>
);

export const ChevronIcon = (p: IconProps) => (
  <Icon size={16} {...p} className="flip" strokeWidth={2.2}>
    <path d="M9 6l6 6-6 6" />
  </Icon>
);

export const ChevronDownIcon = (p: IconProps) => (
  <Icon size={16} {...p} strokeWidth={2.2}>
    <path d="M6 9l6 6 6-6" />
  </Icon>
);

export const ChevronUpIcon = (p: IconProps) => (
  <Icon size={16} {...p} strokeWidth={2.2}>
    <path d="M6 15l6-6 6 6" />
  </Icon>
);

export const MoreIcon = (p: IconProps) => (
  <Icon {...p} stroke="none" fill="currentColor">
    <circle cx="5.5" cy="12" r="1.9" />
    <circle cx="12" cy="12" r="1.9" />
    <circle cx="18.5" cy="12" r="1.9" />
  </Icon>
);

export const PaperclipIcon = (p: IconProps) => (
  <Icon {...p} strokeWidth={1.8}>
    <path d="M10 9v6a2 2 0 0 0 4 0V6a3.5 3.5 0 0 0-7 0v10.5a5 5 0 0 0 10 0V9" transform="rotate(40 12 12)" />
  </Icon>
);

export const ArrowUpIcon = (p: IconProps) => (
  <Icon size={18} {...p} strokeWidth={2.6}>
    <path d="M12 19V6M6 11.5L12 5.5l6 6" />
  </Icon>
);

export const ArrowDownIcon = (p: IconProps) => (
  <Icon size={18} {...p} strokeWidth={2.4}>
    <path d="M12 5v13M6 12.5l6 6 6-6" />
  </Icon>
);

/** A message bubble with an arrow up in it: to the person's previous message (the up arrow alone is Send's). */
export const PreviousMessageIcon = (p: IconProps) => (
  <Icon size={20} {...p} strokeWidth={1.9}>
    <path d="M12 3.5c4.7 0 8.5 3.1 8.5 7s-3.8 7-8.5 7c-1 0-2-.15-2.9-.4L5 19l.9-3.4C4.4 14.3 3.5 12.5 3.5 10.5c0-3.9 3.8-7 8.5-7z" />
    <path d="M12 14V7.5M9.2 10.3 12 7.5l2.8 2.8" />
  </Icon>
);

export const StopIcon = (p: IconProps) => (
  <Icon size={14} {...p} stroke="none" fill="currentColor">
    <rect x="4" y="4" width="16" height="16" rx="3" />
  </Icon>
);

export const SearchIcon = (p: IconProps) => (
  <Icon size={17} {...p} strokeWidth={2.2}>
    <circle cx="10.5" cy="10.5" r="6.5" />
    <path d="M15.5 15.5L20 20" />
  </Icon>
);

export const CloseIcon = (p: IconProps) => (
  <Icon size={18} {...p} strokeWidth={2.2}>
    <path d="M6 6l12 12M18 6L6 18" />
  </Icon>
);

export const ComposeIcon = (p: IconProps) => (
  <Icon {...p} strokeWidth={1.9}>
    <path d="M12 4H6.5A2.5 2.5 0 0 0 4 6.5v11A2.5 2.5 0 0 0 6.5 20h11a2.5 2.5 0 0 0 2.5-2.5V12" />
    <path d="M17.6 3.6a2 2 0 0 1 2.8 2.8L12 14.8l-3.6.8.8-3.6z" />
  </Icon>
);

export const PlusIcon = (p: IconProps) => (
  <Icon size={18} {...p} strokeWidth={2.2}>
    <path d="M12 5v14M5 12h14" />
  </Icon>
);

export const GridIcon = (p: IconProps) => (
  <Icon size={18} {...p} strokeWidth={2}>
    <rect x="4" y="4" width="6.6" height="6.6" rx="1.6" />
    <rect x="13.4" y="4" width="6.6" height="6.6" rx="1.6" />
    <rect x="4" y="13.4" width="6.6" height="6.6" rx="1.6" />
    <rect x="13.4" y="13.4" width="6.6" height="6.6" rx="1.6" />
  </Icon>
);

export const SidebarIcon = (p: IconProps) => (
  <Icon {...p} strokeWidth={1.8} className="flip">
    <rect x="3.5" y="4.5" width="17" height="15" rx="3" />
    <path d="M9.5 4.5v15" />
  </Icon>
);

export const CopyIcon = (p: IconProps) => (
  <Icon size={16} {...p} strokeWidth={1.9}>
    <rect x="8.5" y="8.5" width="11" height="11" rx="2.5" />
    <path d="M15.5 5.5v-.5A2 2 0 0 0 13.5 3h-7A2.5 2.5 0 0 0 4 5.5v7a2 2 0 0 0 2 2h.5" />
  </Icon>
);

export const CheckIcon = (p: IconProps) => (
  <Icon size={16} {...p} strokeWidth={2.4}>
    <path d="M5 12.5l4.5 4.5L19 7.5" />
  </Icon>
);

export const ExclamationIcon = (p: IconProps) => (
  <Icon size={16} {...p} strokeWidth={2.8}>
    <path d="M12 5v8.5M12 18.9v.1" />
  </Icon>
);

export const LockIcon = (p: IconProps) => (
  <Icon size={14} {...p} stroke="none" fill="currentColor">
    <path d="M7.5 10.5V8a4.5 4.5 0 0 1 9 0v2.5h.5a2 2 0 0 1 2 2V19a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-6.5a2 2 0 0 1 2-2zm2 0h5V8a2.5 2.5 0 0 0-5 0z" />
  </Icon>
);

export const FolderIcon = (p: IconProps) => (
  <Icon size={18} {...p} strokeWidth={1.8}>
    <path d="M3.5 7.5A2.5 2.5 0 0 1 6 5h3.4l2 2.2H18a2.5 2.5 0 0 1 2.5 2.5v7.8A2.5 2.5 0 0 1 18 20H6a2.5 2.5 0 0 1-2.5-2.5z" />
  </Icon>
);
