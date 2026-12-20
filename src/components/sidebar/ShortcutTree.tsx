import { ChevronRight, MoreVert } from "@mui/icons-material";
import {
  Alert,
  Button,
  Collapse,
  useMediaQuery,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  Tooltip,
  ListItemButton,
  Menu,
  MenuItem,
  TextField,
} from "@mui/material";
import {
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type DragEvent,
  type ReactNode,
} from "react";
import { flushSync } from "react-dom";
import {
  listShortcutDestinations,
  pinKey,
  type PinEdit,
  type PinNodeRef,
} from "../../pins";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { usePins } from "../../providers/PinsContext";
import { errorCode, errorMessage } from "../../platform/errors";
import { usePlatform } from "../../platform/Platform";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useErrorSink } from "../../hooks/useErrorSink";
import { getViewState, setViewState } from "../../storage/viewState";
import { filterPinTree, type ShortcutNode } from "../../utils/projectPinTree";
import CollectionCount from "./CollectionCount";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import cx from "../../utils/cx";
import css from "./ShortcutTree.module.css";
import HighlightedName from "./HighlightedName";

const DRAG_TYPE = "application/x-xaga-pin";

type Props = {
  nodes: ShortcutNode[];
  filter: string;
  createRequest: number;
  renderTarget: (node: ShortcutNode, count: ReactNode) => ReactNode;
  /** The menu's Edit item for a shortcut whose target has a form. */
  editAction?: (
    node: ShortcutNode
  ) => { label: string; run: () => void } | undefined;
};

export default function ShortcutTree({
  nodes,
  filter,
  createRequest,
  renderTarget,
  editAction,
}: Props) {
  const { countKind } = useCollectionFilter();
  const visibleNodes = useMemo(
    () => filterPinTree(nodes, filter, countKind),
    [nodes, filter, countKind]
  );
  const rootRef = useRef<HTMLDivElement>(null);
  const { organizePins, setPin, tree } = usePins();
  const platform = usePlatform();
  const readOnly = useLibraryReadOnly();
  const { folders, setEditing } = useSmartFolders();
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  const { pushError } = useErrorSink();
  const [storageKey, setStorageKey] = useState<string>();
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [dragging, setDragging] = useState(false);
  const [busy, setBusy] = useState(false);

  const [titleDialog, setTitleDialog] = useState<{
    id?: string;
    parent: string | null;
    title: string;
  }>();

  const [moveDialog, setMoveDialog] = useState<ShortcutNode>();
  const [conflict, setConflict] = useState<string>();
  const [destination, setDestination] = useState("");
  const actionMenuId = useId();

  const [actionMenu, setActionMenu] = useState<{
    anchor: HTMLElement;
    node: ShortcutNode;
  }>();

  useEffect(() => {
    if (createRequest) {
      setConflict(undefined);
      setTitleDialog({ parent: null, title: "" });
    }
  }, [createRequest]);

  useEffect(() => {
    let active = true;
    void (async () => {
      const key = `pins.groups.${await platform.getLibrary()}`;
      const saved = await getViewState<Record<string, boolean>>(key);
      if (active) {
        setExpanded((current) => ({ ...saved, ...current }));
        setStorageKey(key);
      }
    })().catch(pushError);
    return () => {
      active = false;
    };
  }, [platform, pushError]);

  useLayoutEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const headings = [
      ...root.querySelectorAll<HTMLElement>("[data-sticky-group-heading]"),
    ];
    const heights = new Map<HTMLElement, number>();
    const measure = () => {
      const rootSize = parseFloat(
        getComputedStyle(document.documentElement).fontSize
      );
      // Finish all geometry reads before changing any sticky offsets.
      headings.forEach((heading) =>
        heights.set(heading, heading.getBoundingClientRect().height)
      );
      const offsets = headings.map((heading) => {
        let offset = 0;
        let ancestor =
          heading.parentElement?.parentElement?.closest<HTMLElement>(
            "[data-shortcut-group]"
          );
        while (ancestor && root.contains(ancestor)) {
          const parentHeading = ancestor.querySelector<HTMLElement>(
            ":scope > [data-sticky-group-heading]"
          );
          if (parentHeading) offset += heights.get(parentHeading) ?? 0;
          ancestor = ancestor.parentElement?.closest<HTMLElement>(
            "[data-shortcut-group]"
          );
        }
        return `${offset / rootSize}rem`;
      });
      headings.forEach((heading, index) => {
        if (
          heading.style.getPropertyValue("--shortcut-heading-offset") !==
          offsets[index]
        )
          heading.style.setProperty(
            "--shortcut-heading-offset",
            offsets[index]
          );
      });
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    let frame: number | undefined;
    const observer = new ResizeObserver((entries) => {
      // Width changes cannot wrap group labels; only a changed height affects stacking.
      if (
        !entries.some(
          (entry) =>
            (entry.borderBoxSize?.[0]?.blockSize ??
              entry.contentRect.height) !==
            heights.get(entry.target as HTMLElement)
        )
      )
        return;
      if (frame === undefined)
        frame = requestAnimationFrame(() => {
          frame = undefined;
          measure();
        });
    });
    headings.forEach((heading) => observer.observe(heading));
    return () => {
      observer.disconnect();
      if (frame !== undefined) cancelAnimationFrame(frame);
    };
  }, [visibleNodes, filter, expanded]);

  function expand(id: string, value: boolean) {
    setExpanded((current) => ({ ...current, [id]: value }));
  }

  useEffect(() => {
    if (storageKey) void setViewState(storageKey, expanded).catch(pushError);
  }, [storageKey, expanded, pushError]);

  async function execute(
    operation: () => Promise<void>,
    inDialog = false
  ): Promise<boolean> {
    if (busy || readOnly) return false;
    setBusy(true);
    if (inDialog) setConflict(undefined);

    try {
      await operation();
      return true;
    } catch (error) {
      if (inDialog && errorCode(error) === "pins:duplicate-group-path") {
        setConflict(errorMessage(error));
      } else pushError(error);
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function edit(edit: PinEdit, inDialog = false) {
    return execute(() => organizePins(edit), inDialog);
  }

  async function move(
    node: PinNodeRef,
    parent: string | null,
    inDialog = false
  ) {
    if (await edit({ action: "move", node, parent }, inDialog)) {
      if (parent) expand(parent, true);
      setMoveDialog(undefined);
    }
  }

  function drop(event: DragEvent, parent: string | null) {
    if (!event.dataTransfer.types.includes(DRAG_TYPE)) return;
    event.preventDefault();
    event.stopPropagation();
    setDragging(false);
    if (readOnly || busy) return;

    try {
      void move(
        JSON.parse(event.dataTransfer.getData(DRAG_TYPE)) as PinNodeRef,
        parent
      );
    } catch (error) {
      pushError(error);
    }
  }

  function allowDrop(event: DragEvent) {
    if (!readOnly && !busy && event.dataTransfer.types.includes(DRAG_TYPE)) {
      event.preventDefault();
      event.stopPropagation();
      event.dataTransfer.dropEffect = "move";
    }
  }

  function actions(node: ShortcutNode) {
    const open =
      !!actionMenu &&
      pinKey(actionMenu.node.reference) === pinKey(node.reference);
    const label = node.reference.type === "group" ? "folder" : "shortcut";
    const smart = node.reference.type === "smart-folder";

    return (
      <span className={css.NodeActions}>
        <Tooltip
          title={
            node.reference.type === "group"
              ? "Folder actions"
              : "Shortcut actions"
          }
        >
          <span>
            <IconButton
              className={css.NodeActionButton}
              size="small"
              data-testid="shortcut-actions"
              data-target-title={node.title}
              aria-label={`Actions for ${label} ${node.title}`}
              aria-haspopup="menu"
              aria-expanded={open}
              aria-controls={open ? actionMenuId : undefined}
              // Saved criteria stay inspectable in a read-only library.
              disabled={(readOnly && !smart) || busy}
              onClick={(event) =>
                setActionMenu({ anchor: event.currentTarget, node })
              }
            >
              <MoreVert fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
      </span>
    );
  }

  function render(nodes: ShortcutNode[], depth = 0): ReactNode {
    return nodes.map((node) => {
      const group =
        node.reference.type === "group" ? node.reference : undefined;
      const isOpen = !!filter.trim() || (group && expanded[group.id] !== false);

      return (
        <div
          key={pinKey(node.reference)}
          className={css.TreeNode}
          data-shortcut-group={group?.id}
          draggable={!readOnly && !busy}
          onDragStart={(event) => {
            setDragging(true);
            event.stopPropagation();
            event.dataTransfer.setData(
              DRAG_TYPE,
              JSON.stringify(node.reference)
            );
            event.dataTransfer.effectAllowed = "move";
          }}
          onDragEnd={() => setDragging(false)}
          onDragOver={group ? allowDrop : undefined}
          onDrop={group ? (event) => drop(event, group.id) : undefined}
        >
          <div
            className={cx(css.NodeRow, group && depth < 5 && css.StickyGroup)}
            data-group-heading={group?.id}
            data-sticky-group-heading={
              group && depth < 5 ? group.id : undefined
            }
            style={
              group && depth < 5
                ? ({ "--shortcut-heading-depth": depth } as CSSProperties)
                : undefined
            }
            data-actions-open={
              (actionMenu &&
                pinKey(actionMenu.node.reference) === pinKey(node.reference)) ||
              undefined
            }
          >
            {group ? (
              <ListItemButton
                className={css.GroupButton}
                onClick={() => {
                  if (!filter.trim()) expand(group.id, !isOpen);
                }}
                aria-disabled={!!filter.trim()}
                aria-expanded={!!isOpen}
              >
                <ChevronRight
                  sx={{
                    transform: isOpen ? "rotate(90deg)" : undefined,
                    fontSize: "1rem",
                  }}
                />
                <span className={css.GroupTitle} title={node.title}>
                  <HighlightedName name={node.title} />
                </span>
                <span className={css.NodeCount}>
                  <CollectionCount collection={node} />
                </span>
              </ListItemButton>
            ) : (
              <div className={css.TargetRow}>
                {renderTarget(
                  node,
                  <span className={css.NodeCount}>
                    <CollectionCount collection={node} />
                  </span>
                )}
              </div>
            )}
            {actions(node)}
          </div>

          {group && (
            <Collapse
              in={!!isOpen}
              unmountOnExit={false}
              timeout={animate ? "auto" : 0}
            >
              <div className={css.GroupChildrenContainer}>
                <div className={css.GroupChildren}>
                  {node.children?.length ? (
                    render(node.children, depth + 1)
                  ) : (
                    <span className={css.Empty}>Empty</span>
                  )}
                </div>
              </div>
            </Collapse>
          )}
        </div>
      );
    });
  }

  const targetEdit = actionMenu && editAction?.(actionMenu.node);

  return (
    <>
      <div
        ref={rootRef}
        className={css.RootDrop}
        onDragOver={allowDrop}
        onDrop={(event) => drop(event, null)}
      >
        {render(visibleNodes)}
        {dragging && (
          <div className={css.RootDestination}>
            Move to top level of Shortcuts
          </div>
        )}
      </div>

      <Menu
        id={actionMenuId}
        anchorEl={actionMenu?.anchor}
        open={!!actionMenu}
        onClose={() => setActionMenu(undefined)}
      >
        {actionMenu?.node.reference.type === "group" && [
          <MenuItem
            data-testid="add-group"
            key="add"
            disabled={readOnly || busy}
            onClick={() => {
              if (actionMenu?.node.reference.type !== "group") return;
              setConflict(undefined);
              setTitleDialog({
                parent: actionMenu.node.reference.id,
                title: "",
              });
              setActionMenu(undefined);
            }}
          >
            Add folder
          </MenuItem>,
          <MenuItem
            data-testid="rename-group"
            key="rename"
            disabled={readOnly || busy}
            onClick={() => {
              if (actionMenu?.node.reference.type !== "group") return;
              setConflict(undefined);
              setTitleDialog({
                id: actionMenu.node.reference.id,
                parent: null,
                title: actionMenu.node.title,
              });
              setActionMenu(undefined);
            }}
          >
            Rename folder
          </MenuItem>,
        ]}
        {actionMenu?.node.reference.type === "smart-folder" && (
          <MenuItem
            data-testid="edit-smart-folder"
            disabled={busy}
            onClick={() => {
              const reference = actionMenu.node.reference;
              const folder = folders.find(
                (value) =>
                  reference.type === "smart-folder" && value.id === reference.id
              );
              if (folder) setEditing(folder);
              setActionMenu(undefined);
            }}
          >
            {readOnly ? "View criteria" : "Edit Smart Folder"}
          </MenuItem>
        )}
        {targetEdit && (
          <MenuItem
            data-testid="edit-shortcut-target"
            disabled={busy}
            onClick={() => {
              const anchor = actionMenu?.anchor;
              // The dialog returns focus to whatever holds it as it opens.
              flushSync(() => setActionMenu(undefined));
              anchor?.focus();
              targetEdit.run();
            }}
          >
            {targetEdit.label}
          </MenuItem>
        )}
        <MenuItem
          data-testid="move-shortcut"
          disabled={readOnly || busy}
          onClick={() => {
            if (!actionMenu) return;
            setConflict(undefined);
            setMoveDialog(actionMenu.node);
            setDestination("");
            setActionMenu(undefined);
          }}
        >
          Move to…
        </MenuItem>
        <MenuItem
          data-testid="remove-node"
          disabled={readOnly || busy}
          onClick={() => {
            if (!actionMenu) return;
            const reference = actionMenu.node.reference;
            if (reference.type === "group")
              void edit({ action: "removeGroup", id: reference.id });
            else void execute(() => setPin(reference, false));
            setActionMenu(undefined);
          }}
        >
          {actionMenu?.node.reference.type === "group"
            ? "Remove folder"
            : actionMenu?.node.reference.type === "smart-folder"
              ? "Remove Smart Folder"
              : "Remove shortcut"}
        </MenuItem>
      </Menu>

      <Dialog
        open={!!titleDialog}
        onClose={() => !busy && setTitleDialog(undefined)}
      >
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (!titleDialog?.title.trim()) return;
            const dialog = titleDialog;
            void edit(
              dialog.id
                ? {
                    action: "renameGroup",
                    id: dialog.id,
                    title: dialog.title.trim(),
                  }
                : {
                    action: "createGroup",
                    id: crypto.randomUUID(),
                    title: dialog.title.trim(),
                    parent: dialog.parent,
                  },
              true
            ).then((saved) => {
              if (saved) setTitleDialog(undefined);
            });
          }}
        >
          <DialogTitle>
            {titleDialog?.id ? "Rename folder" : "Create folder"}
          </DialogTitle>
          <DialogContent>
            <TextField
              autoFocus
              name="group-title"
              label="Title"
              margin="normal"
              value={titleDialog?.title ?? ""}
              disabled={busy}
              onChange={(event) => {
                setConflict(undefined);
                setTitleDialog(
                  (current) =>
                    current && { ...current, title: event.target.value }
                );
              }}
            />
            {titleDialog && conflict && (
              <Alert severity="error">{conflict}</Alert>
            )}
          </DialogContent>
          <DialogActions>
            <Button
              data-testid="cancel"
              onClick={() => setTitleDialog(undefined)}
              disabled={busy}
            >
              Cancel
            </Button>
            <Button
              data-testid="save"
              type="submit"
              disabled={readOnly || busy || !titleDialog?.title.trim()}
            >
              {titleDialog?.id ? "Save" : "Create folder"}
            </Button>
          </DialogActions>
        </form>
      </Dialog>

      <Dialog
        open={!!moveDialog}
        onClose={() => !busy && setMoveDialog(undefined)}
      >
        <DialogTitle>Move {moveDialog?.title} to…</DialogTitle>
        <DialogContent>
          <TextField
            select
            data-testid="shortcut-destination"
            label="Destination"
            margin="normal"
            slotProps={{
              select: { displayEmpty: true },
              inputLabel: { shrink: true },
            }}
            value={destination}
            fullWidth
            disabled={busy}
            onChange={(event) => {
              setConflict(undefined);
              setDestination(event.target.value);
            }}
          >
            <MenuItem data-testid="shortcuts-root" value="">
              Top level of Shortcuts
            </MenuItem>
            {moveDialog &&
              listShortcutDestinations(
                tree,
                moveDialog.reference.type === "group"
                  ? moveDialog.reference.id
                  : undefined
              ).map((group) => (
                <MenuItem
                  data-testid="shortcut-destination-group"
                  key={group.id}
                  value={group.id}
                >
                  {group.title}
                </MenuItem>
              ))}
          </TextField>
          {moveDialog && conflict && <Alert severity="error">{conflict}</Alert>}
        </DialogContent>

        <DialogActions>
          <Button
            data-testid="cancel"
            disabled={busy}
            onClick={() => setMoveDialog(undefined)}
          >
            Cancel
          </Button>
          <Button
            data-testid="confirm-move"
            disabled={readOnly || busy}
            onClick={() =>
              moveDialog &&
              void move(moveDialog.reference, destination || null, true)
            }
          >
            Move
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
