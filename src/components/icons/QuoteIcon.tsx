import { Icon, type IconProps } from "./Icon";

const MARK =
  "M7 6.25a3 3 0 1 0 .75 5.9c-.25 1.6-1.15 2.85-2.7 3.75a.75.75 0 0 0 .8 1.27C8.7 15.5 10.25 12.9 10.25 9.6 10.25 7.5 9 6.25 7 6.25Z";

/** A closing quotation mark. Turned half around, it is an opening one. */
export function QuoteIcon(props: IconProps) {
  return (
    <Icon {...props} viewBox="0 0 24 24">
      <path d={MARK} />
      <path d={MARK} transform="translate(9.25)" />
    </Icon>
  );
}
