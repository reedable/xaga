import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

export function TagIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M13.3 3.36h5.72a1.62 1.62 0 0 1 1.62 1.62v5.72a2.43 2.43 0 0 1-.71 1.72l-7.51 7.51a2.43 2.43 0 0 1-3.43 0l-4.91-4.91a2.43 2.43 0 0 1 0-3.43l7.51-7.51a2.43 2.43 0 0 1 1.71-.72Z" />
      <circle cx="16.6" cy="7.4" r="1.25" fill="currentColor" stroke="none" />
    </Outline>
  );
}
