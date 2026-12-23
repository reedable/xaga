import { Button, type ButtonProps } from "./Button";

export type IconButtonProps = Omit<ButtonProps, "iconOnly">;

/** A `Button` that shows only an icon. */
export function IconButton(props: IconButtonProps) {
  return <Button {...props} iconOnly />;
}
