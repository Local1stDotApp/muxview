/**
 * iOS, while a conversation's screen follows the keyboard (.screen.vv): the
 * page holds still under it. Safari pans the page for a drag that nothing
 * takes: one that starts on the bar, on the composer, or in a conversation
 * shorter than the screen. It goes as far as 98 pt past the page's end and
 * there reports the part you see as that much shorter, so the composer came
 * to rest that far above the keyboard, and stayed.
 *
 * `touch-action` cannot say this: it starts afresh at every box that clips
 * or scrolls (a title cut with an ellipsis, the message box), and Safari
 * keeps no scroll inside a box that has nothing to scroll, whatever its
 * `overscroll-behavior`. So while the page is held, the browser gets a
 * one-finger drag only where a box under the finger has more than it shows;
 * two fingers still zoom.
 */
let fromX = 0;
let fromY = 0;

function started(event: TouchEvent): void {
  fromX = event.touches[0].clientX;
  fromY = event.touches[0].clientY;
}

function moved(event: TouchEvent): void {
  // Once the browser scrolls for a drag, its moves can't be called off, and need not be.
  if (event.touches.length !== 1 || !event.cancelable) return;
  const touch = event.touches[0];
  const sideways = Math.abs(touch.clientX - fromX) > Math.abs(touch.clientY - fromY);
  for (let box = event.target as Element | null; box; box = box.parentElement) {
    const style = getComputedStyle(box);
    if (hasMore(box, style, sideways)) return;
    // A fixed box (the bar, the composer) moves with nothing it is in.
    if (style.position === "fixed") break;
  }
  event.preventDefault();
}

/** Whether the box scrolls and has more than it shows: down its length, or across for a drag that goes sideways. */
function hasMore(box: Element, style: CSSStyleDeclaration, sideways: boolean): boolean {
  const scrolls = (overflow: string): boolean => overflow === "auto" || overflow === "scroll";
  if (scrolls(style.overflowY) && box.scrollHeight > box.clientHeight + 1) return true;
  return sideways && scrolls(style.overflowX) && box.scrollWidth > box.clientWidth + 1;
}

/** Holds the page still under a screen that follows the keyboard, or lets it go. */
export function holdPage(on: boolean): void {
  if (on) {
    document.addEventListener("touchstart", started, { passive: true });
    document.addEventListener("touchmove", moved, { passive: false });
  } else {
    document.removeEventListener("touchstart", started);
    document.removeEventListener("touchmove", moved);
  }
}
