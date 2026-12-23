import { getCurrentWindow } from "@tauri-apps/api/window";
import type { MouseEvent } from "react";
import { isCaptureMode } from "../platform/captureMode";

function isBackground(event: MouseEvent): boolean {
  if (isCaptureMode) return false;
  const target = event.target as HTMLElement;
  return !target.closest("button, input, a, textarea");
}

function onMouseDown(event: MouseEvent) {
  if (event.button === 0 && isBackground(event))
    void getCurrentWindow().startDragging();
}

function onDoubleClick(event: MouseEvent) {
  if (isBackground(event)) void getCurrentWindow().toggleMaximize();
}

/** Handlers that make an element behave as the window's title bar. */
export const windowDragHandlers = { onMouseDown, onDoubleClick };
