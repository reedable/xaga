import { useMemo, useSyncExternalStore } from "react";
import { localDayKey } from "../utils/localDay";

function subscribe(onChange: () => void) {
  let timer: ReturnType<typeof setTimeout>;
  const schedule = () => {
    const now = new Date();
    const midnight = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() + 1
    );
    timer = setTimeout(update, midnight.getTime() - now.getTime());
  };
  const update = () => {
    clearTimeout(timer);
    schedule();
    onChange();
  };
  schedule();
  // Sleep pauses the timer, so check again when the window is used.
  window.addEventListener("focus", update);
  document.addEventListener("visibilitychange", update);
  return () => {
    clearTimeout(timer);
    window.removeEventListener("focus", update);
    document.removeEventListener("visibilitychange", update);
  };
}

/** The start of the current local calendar day, replaced when the day changes. */
export function useLocalDay(): Date {
  const key = useSyncExternalStore(subscribe, () => localDayKey(new Date()));
  return useMemo(() => new Date(`${key}T00:00`), [key]);
}
