import { useCallback, useLayoutEffect, useRef, type RefObject } from "react";
import { flushSync } from "react-dom";
import { useLayoutMotion } from "./useLayoutMotion";

/** Slides the article's drawer in and out. It starts from, and returns to,
 *  the article's place beside the list, or the edge of the window when it has
 *  none. `done` runs when the slide ends, and the drawer can then close. */
export function useSlideArticle(
  pane: RefObject<HTMLElement | null>,
  place: RefObject<HTMLElement | null>,
  narrow: boolean
) {
  const { timeout, easing } = useLayoutMotion();
  const leaving = useRef(false);
  const latestNarrow = useRef(narrow);
  useLayoutEffect(() => {
    latestNarrow.current = narrow;
  }, [narrow]);
  return useCallback(
    (direction: "in" | "out", done?: () => void) => {
      if (leaving.current) return;
      const element = pane.current;
      if (!timeout || !element || !place.current) return done?.();
      const from = latestNarrow.current
        ? window.innerWidth
        : place.current.getBoundingClientRect().left;
      const width = element.offsetWidth;
      const visible = window.innerWidth - from;
      const options: KeyframeAnimationOptions = {
        duration: timeout,
        easing,
        direction: direction === "in" ? "normal" : "reverse",
        fill: "both",
      };
      // A transform stays smooth while the article loads. Beside the list, it would
      // run apart from the toolbar's width.
      const slide = element.animate(
        latestNarrow.current
          ? [{ transform: `translateX(${width}px)` }, { transform: "none" }]
          : [{ right: `${visible - width}px` }, { right: "0px" }],
        options
      );
      // The toolbar's end stays at the window's edge, so its buttons do not jump
      // when the article takes its place again.
      const toolbar = latestNarrow.current
        ? undefined
        : element
            .querySelector("[data-article-toolbar]")
            ?.animate(
              [{ width: `${visible}px` }, { width: `${width}px` }],
              options
            );
      const backdrop = element.parentElement
        ?.querySelector("[data-testid='article-backdrop']")
        ?.animate([{ opacity: 0 }, { opacity: 1 }], options);
      leaving.current = direction === "out";
      slide.onfinish = () => {
        leaving.current = false;
        // Close before the slide lets go, so the drawer does not show again.
        if (done) flushSync(done);
        slide.cancel();
        toolbar?.cancel();
        backdrop?.cancel();
      };
    },
    [pane, place, timeout, easing]
  );
}
