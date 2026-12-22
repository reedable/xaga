import { useMediaQuery } from "@mui/material";

/** The duration and easing of the layout transitions: inline Search, the
 *  Sidebar, and the List View header. Pass them to a MUI Collapse. A user who
 *  prefers reduced motion gets no transition. */
export function useLayoutMotion() {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  return {
    timeout: animate ? 300 : 0,
    easing: "cubic-bezier(0.4, 0, 0.2, 1)",
  };
}
