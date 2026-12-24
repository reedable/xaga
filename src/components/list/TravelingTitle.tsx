import { useLayoutEffect, useRef, type RefObject } from "react";
import { useLayoutMotion } from "../../hooks/useLayoutMotion";
import css from "./EntityList.module.css";

/** The place and the font of an element's text, relative to `origin`. */
function textFrame(element: Element, origin: DOMRect, width?: number) {
  const box = element.getBoundingClientRect();
  const style = getComputedStyle(element);
  const [top, right, bottom, left] = [
    style.paddingTop,
    style.paddingRight,
    style.paddingBottom,
    style.paddingLeft,
  ].map(parseFloat);
  return {
    transform: `translate(${box.left + left - origin.left}px, ${box.top + top - origin.top}px)`,
    width: `${(width ?? box.width) - left - right}px`,
    lineHeight: `${box.height - top - bottom}px`,
    fontSize: style.fontSize,
    fontWeight: style.fontWeight,
  };
}

/** A copy of the List View's title that moves between the heading and the
 *  collection selector's text while the one replaces the other. Render it only for
 *  the transition; its parent hides the two texts meanwhile. A change of
 *  `toSelector` on the way turns it around where it is. */
export function TravelingTitle({
  title,
  toSelector,
  headingRef,
  selectorRef,
  onArrive,
}: {
  title: string;
  toSelector: boolean;
  headingRef: RefObject<HTMLElement | null>;
  selectorRef: RefObject<HTMLElement | null>;
  /** Must keep its identity between renders. */
  onArrive: () => void;
}) {
  const { timeout, easing } = useLayoutMotion();
  const ref = useRef<HTMLDivElement>(null);
  const ends = useRef<{ heading: Keyframe; selector: Keyframe }>(undefined);
  const animation = useRef<Animation>(undefined);

  useLayoutEffect(() => {
    const copy = ref.current!;
    if (!ends.current) {
      const heading = headingRef.current;
      const selector = selectorRef.current?.querySelector('[role="combobox"]');
      if (!heading || !selector) {
        onArrive();
        return;
      }
      const origin = copy.parentElement!.getBoundingClientRect();
      // The library's buttons, which are open only beside the selector, take their
      // room from the heading.
      const space = heading.parentElement!;
      const width =
        space.getBoundingClientRect().width +
        (space.nextElementSibling?.getBoundingClientRect().width ?? 0);
      ends.current = {
        heading: textFrame(heading, origin, width),
        selector: textFrame(selector, origin),
      };
    }
    const { heading, selector } = ends.current;
    let from = toSelector ? heading : selector;
    if (animation.current) {
      const { transform, width, lineHeight, fontSize, fontWeight } =
        getComputedStyle(copy);
      from = { transform, width, lineHeight, fontSize, fontWeight };
      animation.current.cancel();
    }
    animation.current = copy.animate([from, toSelector ? selector : heading], {
      duration: timeout,
      easing,
      fill: "both",
    });
    animation.current.onfinish = onArrive;
  }, [toSelector, headingRef, selectorRef, onArrive, timeout, easing]);

  return (
    <div
      ref={ref}
      className={css.TravelingTitle}
      data-traveling-title
      aria-hidden
    >
      {title}
    </div>
  );
}
