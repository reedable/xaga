import { useSyncExternalStore } from "react";
import { isIos } from "../utils/isIos";

/** The size of iOS body text until the user changes Text Size, in px. */
const DEFAULT_BODY_SIZE = 17;

let textScale = 1;
const listeners = new Set<() => void>();

// Only an element with the system's text style shows the user's Text Size.
if (isIos) {
  const probe = document.createElement("div");
  probe.ariaHidden = "true";
  probe.style.cssText =
    "font: -apple-system-body; position: fixed; visibility: hidden; width: 1em; height: 1em";
  document.body.append(probe);
  const update = () => {
    const size = parseFloat(getComputedStyle(probe).fontSize);
    textScale = size / DEFAULT_BODY_SIZE;
    document.documentElement.style.setProperty("--text-scale", `${textScale}`);
    for (const listener of listeners) listener();
  };
  update();
  new ResizeObserver(update).observe(probe);
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

/** How much larger than usual the user's iOS Text Size makes text. 1 on the Mac. */
export function useTextScale() {
  return useSyncExternalStore(subscribe, () => textScale);
}
