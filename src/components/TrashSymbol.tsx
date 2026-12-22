import { SvgIcon, type SvgIconProps } from "@mui/material";

/** A thin-stroke trash can with a handle and three slats, traced from the
 *  system toolbar's trash glyph. The viewBox hugs the glyph so it fills the
 *  icon box. */
export function TrashSymbol(props: SvgIconProps) {
  return (
    <SvgIcon viewBox="69 52 310 310" {...props}>
      <g
        fill="none"
        stroke="currentColor"
        strokeWidth="15"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        <path d="M172 125V92a24 24 0 0 1 24-24h52a24 24 0 0 1 24 24v33" />
        <path d="M104 125h239" />
        <path d="M137 125l4 198a24 24 0 0 0 24 24h127a24 24 0 0 0 24-24l4-198" />
        <path d="M188 160v150M228 160v150M268 160v150" />
      </g>
    </SvgIcon>
  );
}
