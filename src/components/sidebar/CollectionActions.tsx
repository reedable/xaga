import { MoreVert } from "@mui/icons-material";
import {
  Dialog,
  IconButton,
  Menu,
  MenuItem,
  Tooltip,
  useMediaQuery,
} from "@mui/material";
import { useId, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import type { PinTarget } from "../../pins";
import ShortcutForm from "../dialogs/ShortcutForm";
import { useShortcutLabel } from "../dialogs/useShortcutLabel";

/** The actions menu of a Topic, Feed, Site, or History row. */
export default function CollectionActions({
  name,
  target,
  onEdit,
}: {
  name: string;
  target: PinTarget;
  /** Absent for a row with nothing to edit. */
  onEdit?: () => void;
}) {
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const readOnly = useLibraryReadOnly();
  const trigger = useRef<HTMLButtonElement>(null);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [shortcutDialog, setShortcutDialog] = useState(false);
  const titleId = useId();
  const shortcutLabel = useShortcutLabel(name, target);

  return (
    <>
      <Tooltip
        title={`Actions for ${name}`}
        slotProps={{ transition: { timeout: animate ? undefined : 0 } }}
      >
        <IconButton
          ref={trigger}
          size="small"
          data-row-action
          data-testid="collection-actions"
          aria-label={`Actions for ${name}`}
          aria-haspopup="menu"
          aria-expanded={!!anchor}
          onClick={(event) => setAnchor(event.currentTarget)}
        >
          <MoreVert fontSize="small" />
        </IconButton>
      </Tooltip>
      <Menu
        transitionDuration={animate ? "auto" : 0}
        anchorEl={anchor}
        open={!!anchor}
        onClose={() => setAnchor(null)}
      >
        {onEdit && (
          <MenuItem
            data-testid="edit-row-collection"
            onClick={() => {
              // The dialog returns focus to whatever holds it as it opens.
              flushSync(() => setAnchor(null));
              trigger.current?.focus();
              onEdit();
            }}
          >
            {`Edit “${name}”`}
          </MenuItem>
        )}
        <MenuItem
          data-testid="collection-shortcut"
          disabled={readOnly}
          onClick={() => {
            setAnchor(null);
            setShortcutDialog(true);
          }}
        >
          {shortcutLabel}
        </MenuItem>
      </Menu>
      <Dialog
        transitionDuration={animate ? undefined : 0}
        open={shortcutDialog}
        onClose={() => setShortcutDialog(false)}
        disableRestoreFocus
        slotProps={{ transition: { onExited: () => trigger.current?.focus() } }}
        aria-labelledby={titleId}
      >
        <ShortcutForm
          name={name}
          target={target}
          titleId={titleId}
          onClose={() => setShortcutDialog(false)}
        />
      </Dialog>
    </>
  );
}
