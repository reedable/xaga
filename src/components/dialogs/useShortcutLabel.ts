import { useContext } from "react";
import { pinKey, type PinTarget } from "../../pins";
import { PinsContext } from "../../providers/PinsContext";

/** Whether the shortcut dialog will add the collection or move it, as the
 *  menu item that opens the dialog and as the dialog's heading. */
export function useShortcutLabel(name: string, target: PinTarget) {
  const pins = useContext(PinsContext)?.pins;
  return pins?.some((pin) => pinKey(pin) === pinKey(target))
    ? { action: "Move in Favorites…", heading: `Move “${name}” in Favorites` }
    : { action: "Add to Favorites…", heading: `Add “${name}” to Favorites` };
}
