import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

const FOLDER =
  "M3 8.25V7a2.25 2.25 0 0 1 2.25-2.25h3.4a2.25 2.25 0 0 1 1.6.66l.84.84a2.25 2.25 0 0 0 1.6.66h6.06A2.25 2.25 0 0 1 21 9.16V17a2.25 2.25 0 0 1-2.25 2.25H5.25A2.25 2.25 0 0 1 3 17Z";

export function FolderIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d={FOLDER} />
      <path d="M3.25 10.25h17.5" />
    </Outline>
  );
}

/** A folder filled by a search. */
export function SmartFolderIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d={FOLDER} />
      <circle cx="11.5" cy="12.25" r="2.35" />
      <path d="m13.3 14.05 1.9 1.9" />
    </Outline>
  );
}
