import { SvgIcon, type SvgIconProps } from "@mui/material";

/** A thin-stroke trash can with a handle and three slats, traced from the
 *  system toolbar's trash glyph. The viewBox hugs the glyph so it fills the
 *  icon box. */
export function TrashSymbol(props: SvgIconProps) {
  return (
    <SvgIcon viewBox="73.5 63.5 300 300" {...props}>
      <g
        fill="none"
        stroke="currentColor"
        strokeWidth="15"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        <path d="M174 125V89.5a16 16 0 0 1 16-16h67a16 16 0 0 1 16 16V125" />
        <path d="M104 125h239" />
        <path d="M134 125L144.4 333a20 20 0 0 0 20 20h118.2a20 20 0 0 0 20-20L313 125" />
        <path d="M181.500 160v158M223.500 160v158M265.500 160v158" />
      </g>
    </SvgIcon>
  );
}
