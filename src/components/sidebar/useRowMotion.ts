import { useReducedMotion } from "framer-motion";

/** The Framer Motion props that glide a row of Favorites to its new place. Rows
 *  move at once when the user prefers reduced motion. */
export function useRowMotion(layout: true | "position" = true) {
  return useReducedMotion()
    ? {}
    : { layout, transition: { duration: 0.3, ease: "easeOut" as const } };
}
