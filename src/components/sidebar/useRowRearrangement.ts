import { useMediaQuery } from "@mui/material";
import { useEffect, useLayoutEffect, useRef } from "react";

// The duration and easing of the rows in Favorites (SidebarEntity).
const timing = { duration: 300, easing: "ease-out" };

/** Glides the mounted rows of a virtual list to their new places when `order`
 *  changes. Virtuoso keeps ownership of the geometry: rows are only drawn with
 *  an offset, and scrolling, which does not change `order`, moves nothing. */
export function useRowRearrangement(
  list: HTMLElement | null,
  order: string,
  enabled: boolean
) {
  const allowed = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const animate = allowed && enabled;
  const frame = useRef<number | null>(null);
  const running = useRef(new Map<Element, Animation>());

  useLayoutEffect(() => {
    // A pending frame already holds the places that the user last saw.
    if (!list || !animate || frame.current !== null) return;
    const animations = running.current;
    const findRows = () => [...list.querySelectorAll("[data-item-index]")];
    const findTop = (row: Element) => row.getBoundingClientRect().top;

    // Virtuoso renders the new order after this effect, so the rows are still
    // in their old places here, including any offset of a running animation.
    const before = new Map(findRows().map((row) => [row, findTop(row)]));
    frame.current = requestAnimationFrame(() => {
      frame.current = null;
      animations.forEach((animation) => animation.cancel());
      animations.clear();
      // Read every place before drawing any row with an offset.
      const moves = findRows().map((row) => ({
        row,
        offset: (before.get(row) ?? NaN) - findTop(row),
      }));
      for (const { row, offset } of moves) {
        if (!offset) continue;
        const animation = row.animate(
          [{ transform: `translateY(${offset}px)` }, { transform: "none" }],
          timing
        );
        animations.set(row, animation);
        animation.onfinish = () => animations.delete(row);
      }
    });
  }, [animate, list, order]);

  useEffect(() => {
    const animations = running.current;
    return () => {
      if (frame.current !== null) cancelAnimationFrame(frame.current);
      frame.current = null;
      animations.forEach((animation) => animation.cancel());
      animations.clear();
    };
  }, [animate, list]);
}
