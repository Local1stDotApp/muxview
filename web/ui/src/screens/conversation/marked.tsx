// Lines the terminal sets after a mark, as Claude Code draws them: the mark
// in a column of its own, so a wrapped or further line starts under the
// text, not under the mark ("⎿  $ cargo test" over "   running 12 tests").

import type { ReactNode } from "react";

/** The mark that hangs a line under the one before. */
const UNDER = "⎿";

/** A line after its mark ("⎿", "●", "※"); an empty mark keeps the column, for a line under a marked one. */
export function MarkedLine({ mark, children, className, dir }: { mark: string; children: ReactNode; className?: string; dir?: "auto" }) {
  return (
    <div className={className ? `marked ${className}` : "marked"} dir={dir}>
      <span className={mark === UNDER || mark === "" ? "mark mark-under" : "mark"} aria-hidden={mark === "" || undefined}>
        {mark}
      </span>
      <span className="marked-text">{children}</span>
    </div>
  );
}

/** Lines read off the screen, some starting "⎿ ": once one of them does, every line keeps the mark's column, so the lines under it stay under its text. */
export function MarkedLines({ lines, className }: { lines: string[]; className: string }) {
  const hangs = lines.some((line) => line.startsWith(UNDER));
  return (
    <>
      {lines.map((line, index) =>
        hangs ? (
          <MarkedLine key={index} className={className} mark={line.startsWith(UNDER) ? UNDER : ""}>
            {line.startsWith(UNDER) ? line.slice(UNDER.length).trimStart() : line}
          </MarkedLine>
        ) : (
          <div key={index} className={className}>
            {line}
          </div>
        ),
      )}
    </>
  );
}
