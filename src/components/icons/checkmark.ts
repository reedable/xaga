/** The app's one checkmark, on a 16-unit grid. */
export const CHECKMARK = "M4.5 8.5 7 11l4.5-6";

/** The checkmark as a CSS mask, for a stylesheet to fill. The theme provides it
 *  as `--checkmark`. */
export const checkmarkMask = `url("data:image/svg+xml,${encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="${CHECKMARK}" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>`
)}")`;
