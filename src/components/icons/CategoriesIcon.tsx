import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** Panels one behind another, as on Categories in Podcasts. */
export function CategoriesIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M10.5 9.9 19 5a1 1 0 0 1 1.5.9v8.3a2 2 0 0 1-1 1.7L11 20.8a1 1 0 0 1-1.5-.9v-8.3a2 2 0 0 1 1-1.7ZM6.4 17.6V9.4a2 2 0 0 1 1-1.7L15 3.3M3.3 15.2V7a2 2 0 0 1 1-1.7l5.6-3.2" />
    </Outline>
  );
}
