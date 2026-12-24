import { Icon, type IconProps } from "./Icon";

/** A cross cut out of a disc: empties a text field. */
export function ClearIcon(props: IconProps) {
  return (
    <Icon {...props} viewBox="0 0 24 24">
      <path
        d="M12 2.5a9.5 9.5 0 0 1 0 19 9.5 9.5 0 0 1 0-19ZM11.1 7.3v3.8H7.3v1.8h3.8v3.8h1.8v-3.8h3.8v-1.8h-3.8V7.3Z"
        fill="currentColor"
        fillRule="evenodd"
        transform="rotate(45 12 12)"
      />
    </Icon>
  );
}
