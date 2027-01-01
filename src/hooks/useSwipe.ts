import { useRef, type TouchEvent } from "react";
import { isIos } from "../utils/isIos";

export type SwipeDirection = "left" | "right";

const DISTANCE = 50;

/** Touch handlers that run `onSwipe` once a finger moves left or right, and mostly
 *  sideways, so a vertical scroll does not count. Only iOS has them. The reader's
 *  document reports its own swipes; see `SWIPE` in `buildEntryHtml`. */
export function useSwipe(
  onSwipe: (direction: SwipeDirection, target: Element) => void
) {
  const start = useRef<{ x: number; y: number } | null>(null);
  if (!isIos) return {};
  return {
    onTouchStart: ({ touches, target, currentTarget }: TouchEvent) => {
      const element = target as Element;
      // Not in a menu or drawer opened from here, nor on a resize handle or field.
      const own =
        currentTarget.contains(element) &&
        !element.closest("[role='separator'], input");
      start.current =
        own && touches.length === 1
          ? { x: touches[0].clientX, y: touches[0].clientY }
          : null;
    },
    onTouchMove: ({ touches, target }: TouchEvent) => {
      if (!start.current) return;
      const x = touches[0].clientX - start.current.x;
      const y = Math.abs(touches[0].clientY - start.current.y);
      if (Math.abs(x) < DISTANCE || Math.abs(x) < 2 * y) return;
      start.current = null;
      onSwipe(x > 0 ? "right" : "left", target as Element);
    },
  };
}
