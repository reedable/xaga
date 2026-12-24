import type { IconProps } from "./Icon";
import { Outline } from "./Outline";

/** A raised hand, which stands for privacy in System Settings. */
export function HandIcon(props: IconProps) {
  return (
    <Outline {...props}>
      <path d="M7.5 13.5V6.4a1.375 1.375 0 0 1 2.75 0V11M10.25 11V4.4a1.375 1.375 0 0 1 2.75 0V11M13 11V5.4a1.375 1.375 0 0 1 2.75 0V11.5M15.75 11.5V8a1.375 1.375 0 0 1 2.75 0v6.25a6.5 6.5 0 0 1-6.5 6.5h-.6a6.5 6.5 0 0 1-5.3-2.75L3.6 14.3a1.4 1.4 0 0 1 2.2-1.7l1.7 1.9" />
    </Outline>
  );
}
