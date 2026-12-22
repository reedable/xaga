import { createSvgIcon } from "@mui/material/utils";

/** A thin-stroke trash can with a handle and three slats, drawn to sit beside
 *  the system toolbar's trash glyph. */
export const TrashSymbol = createSvgIcon(
  <g
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
  >
    <path d="M9 6.5V5.5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v1" />
    <path d="M3.5 6.5h17" />
    <path d="M5.5 6.5l.7 11.6a2.4 2.4 0 0 0 2.4 2.4h6.8a2.4 2.4 0 0 0 2.4-2.4l.7-11.6" />
    <path d="M9.5 10.5v6M12 10.5v6M14.5 10.5v6" />
  </g>,
  "TrashSymbol"
);
