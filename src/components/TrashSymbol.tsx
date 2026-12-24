import { SvgIcon, type SvgIconProps } from "@mui/material";

/** A thin-stroke trash can with a handle and three slats, traced from the
 *  system toolbar's trash glyph. The viewBox leaves the margin of a Material
 *  icon around the glyph, so both look the same size at one font size. */
export function TrashSymbol(props: SvgIconProps) {
  return (
    <SvgIcon viewBox="26 16 395 395" {...props}>
      <g
        fill="none"
        stroke="currentColor"
        strokeWidth="20"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        <path d="M174 125V89.5a16 16 0 0 1 16-16h67a16 16 0 0 1 16 16V125" />
        <path d="M104 125h239" />
        <path d="M134 125L144.4 333a20 20 0 0 0 20 20h118.2a20 20 0 0 0 20-20L313 125" />
        <path d="M181.5 160v158M223.5 160v158M265.5 160v158" />
      </g>
    </SvgIcon>
  );
}
