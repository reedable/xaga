import { useCallback, type MouseEvent } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isCaptureMode } from "../platform/captureMode";

/** Controls and fields keep their own pointer behavior on a drag surface. */
const CONTROLS = "button, input, a, textarea, .MuiInputBase-root";

function isBlank(event: MouseEvent) {
  return !isCaptureMode && !(event.target as HTMLElement).closest(CONTROLS);
}

/** Drags the window from blank space, and maximizes it on double click. */
export function useWindowDrag() {
  const onMouseDown = useCallback((event: MouseEvent) => {
    if (event.button === 0 && isBlank(event))
      void getCurrentWindow().startDragging();
  }, []);
  const onDoubleClick = useCallback((event: MouseEvent) => {
    if (isBlank(event)) void getCurrentWindow().toggleMaximize();
  }, []);
  return { onMouseDown, onDoubleClick };
}
