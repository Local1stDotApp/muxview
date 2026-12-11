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
//
// While it leaves or comes back it lies in the page, so the browser moves
// it with the page, frame for frame. Its place there is one the page has to
// keep right: only `put` sets it, and never below the window's top. Kept by
// each case of a scroll for itself, it was left where it lay when a reader
// came to the page's top in one step (a key, the scrollbar, a flick), or
// when the page scrolled itself, and showed in the middle of the window.

/**
 * Where the bar's layer is:
 * - "page": in the page at `--bar-y`, so it moves with the page;
 * - "pinned": at the top of the window;
 * - "away": out of sight above it, only while the page is held.
 */
type Place = "page" | "pinned" | "away";

let current: BarFollower | null = null;

/**
 * The page scrolls itself to [top] (following the end, keeping the reader's
 * place, a jump, a restore): the bar stays where it is in the window.
 */
export function scrollPage(top: number): void {
  if (current) current.scrollPage(top);
  else window.scrollTo(0, top);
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

export class BarFollower {
  private place: Place = "pinned";
  /** Where the bar lies in the page, while it is there. */
  private y = 0;
  /** How far the page was scrolled when it was last looked at. */
  private last = 0;
  private held = false;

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
    if (current === this) current = null;
  }

  scrollPage(top: number): void {
    const from = this.top();
    window.scrollTo(0, top);
    const to = this.top();
    // The scroll event that follows finds the page where it was left.
    this.last = to;
    if (this.held) return;
    const y = this.place === "page" ? this.y : from;
    const height = this.height();
    if (y + height <= from) {
      // Out of sight above the window: it stays there, however far up the page went, and
      // comes back with the reader's next scroll up. At the page's top it is in its place.
      if (y + height > to) this.show("page", Math.max(0, to - height));
      return;
    }
    // In sight: as much of it as was.
    this.put(to, y + to - from);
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
    if (top === before) return;
    // Where the bar lay in the page: pinned, at the window's top.
    let y = this.place === "page" ? this.y : before;
    if (top < before && top >= this.end() - 1) {
      // Up, onto its end: the end came up past where the page was, as the window grew at its
      // foot (a browser's toolbar folding, the keyboard going) or the page got shorter. The
      // reader didn't scroll, so the bar keeps its place in the window.
      y += top - before;
    } else if (top < before) {
      // Going up: from out of sight it comes in from just above the window.
      y = Math.max(y, before - this.height());
    }
    // Going down, it goes away with the page, from where it lay.
    this.put(top, y);
  };

  /**
   * The bar at [y] in the page, which is scrolled to [top]. Come to the
   * window's top it stays there, pinned; at the page's own top it lies in
   * the page, which is its place. It is never below the window's top.
   */
  private put(top: number, y: number): void {
    if (y < top) this.show("page", Math.max(0, y));
    else if (top > 0) this.show("pinned");
    else this.show("page", 0);
  }

  private show(place: Place, y = 0): void {
    if (place === "page" && (this.place !== "page" || this.y !== y)) this.layer.style.setProperty("--bar-y", `${y}px`);
    this.place = place;
    this.y = y;
    if (this.layer.dataset.bar !== place) this.layer.dataset.bar = place;
  }
}
