import {
  Collapse,
  useMediaQuery,
  DialogActions,
  DialogContent,
  DialogTitle,
  ListItemButton,
  Menu,
  MenuItem,
} from "@mui/material";
import { motion } from "framer-motion";
import { Alert } from "../controls/Alert";
import { RightChevron } from "../icons/Chevrons";
import { Sheet } from "../controls/Sheet";
import { Button } from "../controls/Button";
import { DialogForm, FormRow } from "../controls/DialogForm";
import {
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type DragEvent,
  type ReactNode,
} from "react";
import {
  listFavoriteDestinations,
  favoriteKey,
  type FavoriteEdit,
  type FavoriteNodeRef,
} from "../../favorites";
import { useSmartFolders } from "../../providers/SmartFoldersContext";
import { useFavorites } from "../../providers/FavoritesContext";
import { errorCode, errorMessage, isAppError } from "../../platform/errors";
import { usePlatform } from "../../platform/Platform";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import { useErrorSink } from "../../hooks/useErrorSink";
import { isEntry, type Folder } from "../../types";
import { getViewState, setViewState } from "../../storage/viewState";
import {
  favoriteFolder,
  filterFavoriteTree,
  type ResolvedFavoriteNode,
} from "../../utils/projectFavoriteTree";
import CollectionCount from "./CollectionCount";
import { useCollectionFilter } from "../../hooks/useCollectionFilter";
import cx from "../../utils/cx";
import css from "./FavoriteTree.module.css";
import type { HeaderDropTarget } from "./ExpandableList";
import { SidebarListLayoutContext } from "./SidebarListLayoutContext";
import HighlightedName from "./HighlightedName";
import Dropdown from "../Dropdown";
import DeleteAlert from "../dialogs/DeleteAlert";
import FolderDialog, { type FolderDraft } from "../dialogs/FolderDialog";
import { useRowMotion } from "./useRowMotion";
import { useMarkCollectionRead } from "./useMarkCollectionRead";
import { useRowContextMenu } from "./useRowContextMenu";

const DRAG_TYPE = "application/x-xaga-favorite";

type Props = {
  nodes: ResolvedFavoriteNode[];
  filter: string;
  renderTarget: (node: ResolvedFavoriteNode, count: ReactNode) => ReactNode;
  /** The section around the rows. Its header receives drops for the top level. */
  renderSection: (rows: ReactNode, header: HeaderDropTarget) => ReactNode;
  /** The menu's Edit item for a favorite whose target has a form. */
  editAction?: (
    node: ResolvedFavoriteNode
  ) => { label: string; run: () => void } | undefined;
  /** The folder whose items are listed. */
  openFolderId?: string;
  onOpenFolder: (folder: Folder) => void;
};

export default function FavoriteTree({
  nodes,
  filter,
  renderTarget,
  renderSection,
  editAction,
  openFolderId,
  onOpenFolder,
}: Props) {
  const { countKind } = useCollectionFilter();
  const visibleNodes = useMemo(
    () => filterFavoriteTree(nodes, filter, countKind),
    [nodes, filter, countKind]
  );
  const rootRef = useRef<HTMLDivElement>(null);
  const { organizeFavorites, setFavorite, tree } = useFavorites();
  const platform = usePlatform();
  const readOnly = useLibraryReadOnly();
  const { folders, setEditing } = useSmartFolders();
  const animate = useMediaQuery("(prefers-reduced-motion: no-preference)");
  // Position only: the sticky offsets are measured from the heading heights.
  const headingMotion = useRowMotion("position");
  const { pushError } = useErrorSink();
  const [storageKey, setStorageKey] = useState<string>();
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [dragged, setDragged] = useState<FavoriteNodeRef>();
  // Where a drop would move the dragged row: a folder's ID, or null for the
  // top level. Undefined while no drop is possible.
  const [dropParent, setDropParent] = useState<string | null>();
  const lastEntered = useRef<EventTarget>(null);
  const compact = useContext(SidebarListLayoutContext)?.compact ?? false;
  const [busy, setBusy] = useState(false);

  const [folderDraft, setFolderDraft] = useState<FolderDraft>();

  const [moveDialog, setMoveDialog] = useState<ResolvedFavoriteNode>();
  const [deletion, setDeletion] = useState<ResolvedFavoriteNode>();
  const [conflict, setConflict] = useState<string>();
  const [destination, setDestination] = useState("");
  const rowMenu = useRowContextMenu<ResolvedFavoriteNode>();
  // Undefined once the menu closes, so a second click as it fades does nothing.
  const actionMenu = rowMenu.opened?.value;
  const menuNode = rowMenu.latestValue;
  const menuTarget = menuNode?.target;
  const menuCollection =
    favoriteFolder(menuNode) ?? (isEntry(menuTarget) ? undefined : menuTarget);
  const markAllRead = useMarkCollectionRead(menuCollection, rowMenu.close);

  useEffect(() => {
    let active = true;
    void (async () => {
      const library = await platform.getLibrary();
      const key = `favorites.groups.${library}`;
      const saved =
        (await getViewState<Record<string, boolean>>(key)) ??
        // Saved by versions before 0.33.
        (await getViewState<Record<string, boolean>>(`pins.groups.${library}`));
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
            "[data-favorite-group]"
          );
        while (ancestor && root.contains(ancestor)) {
          const parentHeading = ancestor.querySelector<HTMLElement>(
            ":scope > [data-sticky-group-heading]"
          );
          if (parentHeading) offset += heights.get(parentHeading) ?? 0;
          ancestor = ancestor.parentElement?.closest<HTMLElement>(
            "[data-favorite-group]"
          );
        }
        return `${offset / rootSize}rem`;
      });
      headings.forEach((heading, index) => {
        if (
          heading.style.getPropertyValue("--favorite-heading-offset") !==
          offsets[index]
        )
          heading.style.setProperty(
            "--favorite-heading-offset",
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
      if (inDialog && errorCode(error) === "favorites:duplicate-group-path") {
        setConflict(errorMessage(error));
      } else pushError(error);
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function edit(edit: FavoriteEdit, inDialog = false) {
    return execute(() => organizeFavorites(edit), inDialog);
  }

  async function move(
    node: FavoriteNodeRef,
    parent: string | null,
    inDialog = false
  ) {
    if (await edit({ action: "move", node, parent }, inDialog)) {
      if (parent) expand(parent, true);
      setMoveDialog(undefined);
    }
  }

  /** A Smart Folder is created at the top level, and stays there if this fails. */
  async function placeSmartFolder(id: string, parent: string) {
    try {
      await organizeFavorites({
        action: "move",
        node: { type: "smart-folder", id },
        parent,
      });
      expand(parent, true);
    } catch (error) {
      pushError({
        code: "app:error",
        message: `The Smart Folder was created at the top level of Favorites. It could not be put in the folder. ${errorMessage(error)}`,
        detail: isAppError(error) ? error.detail : "",
      });
    }
  }

  /** A folder or a Smart Folder is a record that exists only in Favorites. */
  async function deleteNode({ reference }: ResolvedFavoriteNode) {
    const deleted =
      reference.type === "group"
        ? await edit({ action: "deleteGroup", id: reference.id })
        : await execute(() => setFavorite(reference, false));
    if (deleted) setDeletion(undefined);
  }

  function endDrag() {
    setDragged(undefined);
    setDropParent(undefined);
  }

  function drop(event: DragEvent, parent: string | null) {
    if (!event.dataTransfer.types.includes(DRAG_TYPE)) return;
    event.preventDefault();
    event.stopPropagation();
    endDrag();
    if (readOnly || busy) return;

    try {
      void move(
        JSON.parse(event.dataTransfer.getData(DRAG_TYPE)) as FavoriteNodeRef,
        parent
      );
    } catch (error) {
      pushError(error);
    }
  }

  function allowDrop(event: DragEvent, parent: string | null) {
    if (readOnly || busy || !event.dataTransfer.types.includes(DRAG_TYPE))
      return;
    event.stopPropagation();
    // A folder cannot move into itself or a folder within it.
    if (
      dragged?.type === "group" &&
      event.currentTarget.closest(
        `[data-favorite-group="${CSS.escape(dragged.id)}"]`
      )
    ) {
      setDropParent(undefined);
      return;
    }
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    setDropParent(parent);
  }

  function render(nodes: ResolvedFavoriteNode[], depth = 0): ReactNode {
    return nodes.map((node) => {
      const group =
        node.reference.type === "group" ? node.reference : undefined;
      const folder = favoriteFolder(node);
      const isExpanded =
        !!filter.trim() || (group && expanded[group.id] !== false);
      const isOpen = !!group && group.id === openFolderId;

      // The heading moves without its children, which animate on their own.
      const Row = group ? motion.div : "div";

      return (
        <div
          key={favoriteKey(node.reference)}
          className={cx(
            css.TreeNode,
            group && dropParent === group.id && css.DropTarget
          )}
          data-favorite-group={group?.id}
          draggable={!readOnly && !busy}
          onDragStart={(event) => {
            // WebKit cancels a drag whose source is covered as it starts, as the
            // compact top-level target can do.
            setTimeout(() => setDragged(node.reference));
            event.stopPropagation();
            event.dataTransfer.setData(
              DRAG_TYPE,
              JSON.stringify(node.reference)
            );
            event.dataTransfer.effectAllowed = "move";
          }}
          onDragEnd={endDrag}
          onDragOver={group ? (event) => allowDrop(event, group.id) : undefined}
          onDrop={group ? (event) => drop(event, group.id) : undefined}
        >
          <Row
            {...(group ? headingMotion : {})}
            className={cx(css.NodeRow, group && depth < 5 && css.StickyGroup)}
            data-group-heading={group?.id}
            data-sticky-group-heading={
              group && depth < 5 ? group.id : undefined
            }
            style={
              group && depth < 5
                ? ({ "--favorite-heading-depth": depth } as CSSProperties)
                : undefined
            }
            data-target-title={node.title}
            {...rowMenu.bind(
              node,
              // Saved criteria stay inspectable in a read-only library.
              (readOnly && !group && node.reference.type !== "smart-folder") ||
                busy
            )}
          >
            {folder ? (
              <div className={cx(css.GroupRow, isOpen && css.Open)}>
                <ListItemButton
                  className={css.GroupToggle}
                  onClick={() => {
                    if (!filter.trim()) expand(folder.id, !isExpanded);
                  }}
                  aria-disabled={!!filter.trim()}
                  aria-expanded={!!isExpanded}
                  aria-label={`Contents of ${folder.title}`}
                >
                  <RightChevron className={css.GroupChevron} />
                </ListItemButton>
                <ListItemButton
                  className={css.GroupName}
                  onClick={() => onOpenFolder(folder)}
                  aria-current={isOpen || undefined}
                >
                  <span className={css.GroupTitle}>
                    <HighlightedName name={folder.title} />
                  </span>
                  <span className={css.NodeCount}>
                    <CollectionCount collection={folder} />
                  </span>
                </ListItemButton>
              </div>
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
          </Row>

          {group && (
            <Collapse
              in={!!isExpanded}
              unmountOnExit={false}
              timeout={animate ? "auto" : 0}
            >
              <div className={css.GroupChildrenContainer}>
                <div className={css.GroupChildren}>
                  {node.children?.length ? (
                    render(node.children, depth + 1)
                  ) : (
                    // A sentence, so it cannot pass for a favorite's name.
                    <span className={css.Empty}>No Favorites in Folder</span>
                  )}
                </div>
              </div>
            </Collapse>
          )}
        </div>
      );
    });
  }

  const topLevelDrop = {
    // Entering an element comes before leaving the last one, so only leaving
    // the element that was entered last leaves the target.
    onDragEnter: (event: DragEvent) => {
      lastEntered.current = event.target;
    },
    onDragLeave: (event: DragEvent) => {
      if (event.target === lastEntered.current) setDropParent(undefined);
    },
    onDragOver: (event: DragEvent) => allowDrop(event, null),
    onDrop: (event: DragEvent) => drop(event, null),
  };
  const topLevelClass = cx(
    dragged && css.TopLevelTarget,
    dropParent === null && css.DropTarget
  );

  const targetEdit = menuNode && editAction?.(menuNode);

  return (
    <>
      {renderSection(
        <div ref={rootRef} className={css.RootDrop} {...topLevelDrop}>
          {render(visibleNodes)}
          {/* Compact mode shows no section headers. */}
          {dragged && compact && (
            <div className={cx(css.RootDestination, topLevelClass)}>
              Move to top level of Favorites
            </div>
          )}
        </div>,
        { ...topLevelDrop, className: topLevelClass }
      )}

      <Menu {...rowMenu.menuProps}>
        {menuNode?.reference.type === "group" && [
          <MenuItem
            data-testid="add-group"
            key="add"
            disabled={readOnly || busy}
            onClick={() => {
              if (actionMenu?.reference.type !== "group") return;
              // The dialog keeps the focus only if the menu closes first.
              rowMenu.close();
              setFolderDraft({
                parent: actionMenu.reference.id,
                title: "",
              });
            }}
          >
            New Folder…
          </MenuItem>,
          <MenuItem
            data-testid="add-smart-folder"
            key="add-smart-folder"
            disabled={readOnly || busy}
            onClick={() => {
              if (actionMenu?.reference.type !== "group") return;
              const parent = actionMenu.reference.id;
              // The dialog keeps the focus only if the menu closes first.
              rowMenu.close();
              setEditing(null, (id) => placeSmartFolder(id, parent));
            }}
          >
            New Smart Folder…
          </MenuItem>,
          <MenuItem
            data-testid="rename-group"
            key="rename"
            disabled={readOnly || busy}
            onClick={() => {
              if (actionMenu?.reference.type !== "group") return;
              // The dialog keeps the focus only if the menu closes first.
              rowMenu.close();
              setFolderDraft({
                id: actionMenu.reference.id,
                parent: null,
                title: actionMenu.title,
              });
            }}
          >
            Rename Folder…
          </MenuItem>,
        ]}
        {menuNode?.reference.type === "smart-folder" && (
          <MenuItem
            data-testid="edit-smart-folder"
            disabled={busy}
            onClick={() => {
              if (!actionMenu) return;
              const reference = actionMenu.reference;
              const folder = folders.find(
                (value) =>
                  reference.type === "smart-folder" && value.id === reference.id
              );
              rowMenu.close();
              if (folder) setEditing(folder);
            }}
          >
            {readOnly ? "View Criteria…" : "Edit Smart Folder…"}
          </MenuItem>
        )}
        {targetEdit && (
          <MenuItem
            data-testid="edit-favorite-target"
            disabled={busy}
            onClick={() => {
              if (!actionMenu) return;
              // The dialog returns focus to whatever holds it as it opens.
              rowMenu.close();
              targetEdit.run();
            }}
          >
            {targetEdit.label}
          </MenuItem>
        )}
        {menuCollection && <MenuItem {...markAllRead} />}
        <MenuItem
          data-testid="move-favorite"
          disabled={readOnly || busy}
          onClick={() => {
            if (!actionMenu) return;
            setConflict(undefined);
            setMoveDialog(actionMenu);
            setDestination("");
            rowMenu.close();
          }}
        >
          Move to…
        </MenuItem>
        <MenuItem
          data-testid="remove-node"
          disabled={readOnly || busy}
          onClick={() => {
            if (!actionMenu) return;
            const reference = actionMenu.reference;
            rowMenu.close();
            if (reference.type === "group" || reference.type === "smart-folder")
              setDeletion(actionMenu);
            else void execute(() => setFavorite(reference, false));
          }}
        >
          {menuNode?.reference.type === "group"
            ? "Delete Folder…"
            : menuNode?.reference.type === "smart-folder"
              ? "Delete Smart Folder…"
              : "Remove from Favorites"}
        </MenuItem>
      </Menu>

      {deletion && (
        <DeleteAlert
          open
          kind={deletion.reference.type === "group" ? "Folder" : "Smart Folder"}
          name={deletion.title}
          busy={busy}
          disabled={readOnly}
          onCancel={() => setDeletion(undefined)}
          onDelete={() => void deleteNode(deletion)}
        />
      )}

      <FolderDialog draft={folderDraft} onChange={setFolderDraft} />

      <Sheet
        kind="prompt"
        open={!!moveDialog}
        onClose={() => !busy && setMoveDialog(undefined)}
      >
        <DialogTitle>Move {moveDialog?.title} to…</DialogTitle>
        <DialogContent>
          <DialogForm>
            <FormRow label="Destination">
              {({ labelId }) => (
                <Dropdown
                  data-testid="favorite-destination"
                  labelId={labelId}
                  displayEmpty
                  value={destination}
                  disabled={busy}
                  onChange={(event) => {
                    setConflict(undefined);
                    setDestination(event.target.value);
                  }}
                >
                  <MenuItem data-testid="favorites-root" value="">
                    Top Level of Favorites
                  </MenuItem>
                  {moveDialog &&
                    listFavoriteDestinations(
                      tree,
                      moveDialog.reference.type === "group"
                        ? moveDialog.reference.id
                        : undefined
                    ).map((group) => (
                      <MenuItem
                        data-testid="favorite-destination-group"
                        key={group.id}
                        value={group.id}
                      >
                        {group.title}
                      </MenuItem>
                    ))}
                </Dropdown>
              )}
            </FormRow>
            {moveDialog && conflict && (
              <Alert severity="error">{conflict}</Alert>
            )}
          </DialogForm>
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
            variant="primary"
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
      </Sheet>
    </>
  );
}
