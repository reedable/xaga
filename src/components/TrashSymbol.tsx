import { SvgIcon, type SvgIconProps } from "@mui/material";

/** A thin-stroke trash can with a handle and three slats, drawn to sit beside
 *  the system toolbar's trash glyph. The viewBox is cropped to the glyph so it
 *  fills the icon box. */
export function TrashSymbol(props: SvgIconProps) {
  return (
    <SvgIcon viewBox="2.5 2.5 19 19" {...props}>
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
      </g>
    </SvgIcon>
  );
}
