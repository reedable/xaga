import { useContext } from "react";
import { pinKey, type PinTarget } from "../../pins";
import { PinsContext } from "../../providers/PinsContext";

/** Says whether the shortcut dialog will add the collection or move it. */
export function useShortcutLabel(name: string, target: PinTarget): string {
  const pins = useContext(PinsContext)?.pins;
  return pins?.some((pin) => pinKey(pin) === pinKey(target))
    ? `Move “${name}” in Favorites`
    : `Add “${name}” to Favorites`;
}
