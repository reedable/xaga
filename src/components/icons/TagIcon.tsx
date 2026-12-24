import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function TagIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M13.2 4h5.3A1.5 1.5 0 0 1 20 5.5v5.3a2.25 2.25 0 0 1-.66 1.59l-6.95 6.95a2.25 2.25 0 0 1-3.18 0l-4.55-4.55a2.25 2.25 0 0 1 0-3.18l6.95-6.95A2.25 2.25 0 0 1 13.2 4Z" />
      <circle cx="16.25" cy="7.75" r="1.15" fill="currentColor" stroke="none" />
    </Outline>
  );
}
