import {
  useLayoutEffect,
  useState,
  type KeyboardEvent,
  type MouseEvent,
} from "react";
import { flushSync } from "react-dom";

type Opened<T> = {
  /** What the menu was opened for. */
  value: T;
  /** Where the menu opens, in viewport coordinates. */
  position: { top: number; left: number };
  /** The row's own control, which takes focus back when the menu closes. */
  focus: HTMLElement | null;
};

const FOCUSABLE = "button, [role='button'], a[href], [tabindex='0']";

/** The row's own control: the row itself when it takes focus, else the first inside. */
function focusTarget(row: HTMLElement) {
  return row.hasAttribute("tabindex")
    ? row
    : row.querySelector<HTMLElement>(FOCUSABLE);
}

/**
 * Context menus for rows. A secondary click, Control-click, or the context-menu
 * key (Shift+F10 elsewhere) on a row opens the menu, and closing it returns
 * focus to the row. Spread `bind(value)` on the row's element; render the menu
 * beside the rows, not inside one, so the menu's own events do not reach a row.
 */
export type RowContextMenu<T = undefined> = ReturnType<
  typeof useRowContextMenu<T>
>;

export function useRowContextMenu<T = undefined>() {
  const [opened, setOpened] = useState<Opened<T>>();
  // The menu fades out after it closes, and its dialogs outlive it.
  const [latest, setLatest] = useState<Opened<T>>();
  if (opened && opened !== latest) setLatest(opened);

  // Styles use this to show which row the open menu acts on.
  const openedRow = opened?.focus;
  useLayoutEffect(() => {
    openedRow?.setAttribute("data-menu-open", "");
    return () => openedRow?.removeAttribute("data-menu-open");
  }, [openedRow]);

  /** `disabled` leaves the row's browser behavior alone. */
  function bind(value: T, disabled = false) {
    if (disabled) return {};
    return {
      onContextMenu(event: MouseEvent<HTMLElement>) {
        event.preventDefault();
        event.stopPropagation();
        setOpened({
          value,
          position: { top: event.clientY, left: event.clientX },
          focus: focusTarget(event.currentTarget),
        });
      },
      onKeyDown(event: KeyboardEvent<HTMLElement>) {
        if (
          !(
            event.key === "ContextMenu" ||
            (event.shiftKey && event.key === "F10")
          )
        )
          return;
        event.preventDefault();
        event.stopPropagation();
        const row = event.currentTarget;
        const bounds = row.getBoundingClientRect();
        setOpened({
          value,
          position: {
            top: bounds.bottom,
            left: bounds.left + bounds.width / 2,
          },
          focus:
            event.target instanceof HTMLElement &&
            event.target.matches(FOCUSABLE)
              ? event.target
              : focusTarget(row),
        });
      },
    };
  }

  /** Closes the menu and returns focus to the row. */
  function close() {
    // Focus moves once the menu's focus trap is gone.
    flushSync(() => setOpened(undefined));
    opened?.focus?.focus();
  }

  /** The props that anchor a MUI Menu where the row's menu opened. */
  const menuProps = {
    open: !!opened,
    anchorReference: "anchorPosition" as const,
    anchorPosition: latest?.position,
    disableRestoreFocus: true,
    onClose: close,
    slotProps: {
      root: {
        // The browser's own menu does not open over this one.
        onContextMenu(event: MouseEvent<HTMLElement>) {
          event.preventDefault();
          close();
        },
      },
    },
  };

  return {
    bind,
    /** Opens the menu for an event that `bind` cannot receive, as from an iframe. */
    open: setOpened,
    opened,
    /** What the menu last opened for, kept after it closes. Render from this. */
    latestValue: latest?.value,
    close,
    menuProps,
  };
}
