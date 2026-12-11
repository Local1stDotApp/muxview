// The page's bar belongs to the page. It scrolls away with what is under it
// and comes back as soon as the reader scrolls up, moving exactly as far as
// the page does, as Safari's own toolbar and the apps' top bars on Android
// (Material's enterAlways) do.
//
// It is never a band pinned across the top of the window: Safari 26 and
// later paint the status bar, opaque, in the colour of a fixed or sticky box
// that spans the window's top edge, even a clear one. That hides the page
// there and makes the page look like an app under a title bar. Pinned, the
// bar's layer is a box with no width, which Safari leaves alone, and the
// controls float over the page as glass of their own.

/**
 * Where the bar's layer is:
 * - "page": in the page at `--bar-y`, so it moves with the page;
 * - "pinned": at the top of the window;
 * - "away": out of sight above it, only while the page is held.
 */
type Place = "page" | "pinned" | "away";

let current: BarFollower | null = null;

/** A scroll the page makes itself (following the end, keeping the reader's place, a restore): the bar stays as it is. */
export function pageScrolls(): void {
  current?.quiet();
}

/**
 * While the conversation's screen follows the keyboard, the page itself
 * doesn't scroll: the bar shows whole if any of it showed, or stays away,
 * until the page is let go. Hold before the page stops scrolling, let go
 * once it scrolls again where it was.
 */
export function holdBar(on: boolean): void {
  current?.hold(on);
}

/** The page opens anew where it lands, as the conversation does once what it read first is drawn: its bar shows. */
export function showBar(): void {
  current?.reveal();
}

export class BarFollower {
  private place: Place = "pinned";
  private y = 0;
  private last = 0;
  private held = false;
  private quieting = false;
  private quietFrame = 0;

  constructor(private readonly layer: HTMLElement) {}

  start(): void {
    current = this;
    this.last = this.top();
    // A page opens with its bar in sight, wherever it was scrolled to.
    this.show("pinned");
    window.addEventListener("scroll", this.onScroll, { passive: true });
  }

  stop(): void {
    window.removeEventListener("scroll", this.onScroll);
    cancelAnimationFrame(this.quietFrame);
    if (current === this) current = null;
  }

  /** The scroll events of this frame are the page's own. They come before the frame's animation callbacks. */
  quiet(): void {
    this.quieting = true;
    cancelAnimationFrame(this.quietFrame);
    this.quietFrame = requestAnimationFrame(() => {
      this.quieting = false;
      this.last = this.top();
    });
  }

  /** In sight at the window's top, as when the page opened. */
  reveal(): void {
    if (!this.held) this.show("pinned");
  }

  hold(on: boolean): void {
    if (on === this.held) return;
    if (on) {
      if (this.place === "page") this.show(this.y + this.height() > this.top() ? "pinned" : "away");
      this.held = true;
      return;
    }
    this.held = false;
    this.last = this.top();
    // Gone, it waits just above the window, to come back with the next scroll up.
    if (this.place === "away") this.show("page", Math.max(0, this.last - this.height()));
  }

  /** How far the page is scrolled, inside its range: Safari's bounce at either end moves nothing. */
  private top(): number {
    return Math.min(Math.max(window.scrollY, 0), this.end());
  }

  /** How far the page can scroll. */
  private end(): number {
    return Math.max(0, document.documentElement.scrollHeight - window.innerHeight);
  }

  private height(): number {
    return (this.layer.firstElementChild as HTMLElement | null)?.offsetHeight ?? 0;
  }

  private onScroll = (): void => {
    if (this.held) return;
    const top = this.top();
    const before = this.last;
    this.last = top;
    if (this.quieting || top === before) return;
    // Up, onto its end: the end came up past where the page was, as the window grew at its
    // foot (a browser's toolbar folding, the keyboard going) or the page got shorter. The
    // reader didn't scroll, so the bar keeps its place in the window, or at the page's top
    // takes its own.
    if (top < before && top >= this.end() - 1) {
      if (top <= 0) this.show("page", 0);
      else if (this.place === "page") this.show("page", Math.max(0, this.y + top - before));
      return;
    }
    if (this.place === "pinned") {
      // At the page's top it is in its own place; going down, it leaves from where it was.
      if (top <= 0) this.show("page", 0);
      else if (top > before) this.show("page", before);
      return;
    }
    // In the page, it goes away with the page.
    if (top > before) return;
    // Going up: from out of sight it comes in from just above the window, then stays at its top.
    let y = this.y;
    if (y + this.height() <= before) y = Math.max(0, before - this.height());
    if (top > 0 && y >= top) this.show("pinned");
    else this.show("page", y);
  };

  private show(place: Place, y = 0): void {
    if (place === "page" && (this.place !== "page" || this.y !== y)) this.layer.style.setProperty("--bar-y", `${y}px`);
    this.place = place;
    this.y = y;
    if (this.layer.dataset.bar !== place) this.layer.dataset.bar = place;
  }
}
