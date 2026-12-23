import { Box, Chip, TextField, Typography } from "@mui/material";
import { Button } from "../controls/Button";
import {
  Fragment,
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import type { EntryTagChange, Tag, TagMerge } from "../../domain";
import { usePlatform } from "../../platform/Platform";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import {
  TAG_NAME_INPUT,
  groupTagsByFirstCharacter,
  tagChosenByName,
  tagNameComparison,
  resolveMergedTagIds,
  retainTagMerges,
} from "../../utils/tags";
import cx from "../../utils/cx";
import { TagActions } from "../TagActions";
import { useRowContextMenu } from "../sidebar/useRowContextMenu";
import fields from "../controls/RegularFields.module.css";
import css from "./EntityTags.module.css";

function applyChange(ids: Set<string>, change: EntryTagChange) {
  const next = new Set(ids);
  if (change.assigned) next.add(change.tagId);
  else next.delete(change.tagId);
  return next;
}

/** The groups that no single character makes. */
const GROUP_LABELS: Record<string, string> = { digits: "0–9", others: "A–Z" };

export function EntityTags({
  entryId,
  annotationId,
  readOnly: targetReadOnly = false,
  onShowTags,
}: {
  entryId: string;
  annotationId?: string;
  readOnly?: boolean;
  /** Shows the Tags in the Sidebar, where the user manages them. */
  onShowTags?: () => void;
}) {
  const platform = usePlatform();
  const readAssignments = useCallback(
    (signal: AbortSignal) =>
      annotationId !== undefined
        ? platform.readAnnotationTags(signal, entryId, annotationId)
        : platform.readEntryTags(signal, entryId),
    [annotationId, entryId, platform]
  );

  const { pushError } = useErrorSink();
  const libraryReadOnly = useLibraryReadOnly();
  const readOnly = libraryReadOnly || targetReadOnly;
  const [tags, setTags] = useState<Tag[]>([]);
  const [deleting, setDeleting] = useState<string[]>([]);
  const [assigned, setAssigned] = useState<Set<string>>(new Set());
  const [loaded, setLoaded] = useState(false);
  const [failed, setFailed] = useState(false);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const mergeHistory = useRef<TagMerge[]>([]);
  const assignmentRequest = useRef(0);
  const pending = useRef(false);
  const live = useRef(false);
  const input = useRef<HTMLInputElement>(null);
  const tagMenu = useRowContextMenu<Tag>();
  // The menu's dialogs outlive the menu itself, so keep the tag they act on.
  const [menuTag, setMenuTag] = useState<Tag>();
  if (tagMenu.opened && tagMenu.opened.value !== menuTag)
    setMenuTag(tagMenu.opened.value);

  useEffect(() => {
    live.current = true;
    const controller = new AbortController();
    const initialChanges = new Map<string, EntryTagChange>();
    let loading = true;
    let receivedSnapshot = false;
    let assignmentsRefreshed = false;
    mergeHistory.current = [];
    const refreshAssignments = async () => {
      const request = ++assignmentRequest.current;
      try {
        const ids = await readAssignments(controller.signal);
        if (
          !controller.signal.aborted &&
          request === assignmentRequest.current
        ) {
          assignmentsRefreshed = true;
          setAssigned(new Set(resolveMergedTagIds(ids, mergeHistory.current)));
        }
      } catch (error) {
        if (!controller.signal.aborted) pushError(error);
      }
    };
    const cleanups: (() => void)[] = [];

    const retain = (cleanup: () => void) => {
      if (controller.signal.aborted) cleanup();
      else cleanups.push(cleanup);
    };

    const addDefinition = (tag: Tag) => {
      if (!controller.signal.aborted)
        setTags((current) => [
          ...current.filter((item) => item.id !== tag.id),
          tag,
        ]);
    };

    void (async () => {
      try {
        retain(await platform.onTagCreated(addDefinition));
        retain(
          await platform.onTagsChanged((snapshot) => {
            if (!controller.signal.aborted) {
              receivedSnapshot = true;
              setTags(snapshot.tags);
              setDeleting(snapshot.deleting);
              mergeHistory.current = retainTagMerges(
                mergeHistory.current,
                snapshot.merging
              );
              setAssigned(
                (ids) => new Set(resolveMergedTagIds(ids, mergeHistory.current))
              );
              if (mergeHistory.current.length) void refreshAssignments();
            }
          })
        );

        retain(
          await (
            annotationId !== undefined
              ? platform.onAnnotationTagsChanged.bind(platform)
              : platform.onEntryTagsChanged.bind(platform)
          )((change) => {
            if (
              change.entryId !== entryId ||
              controller.signal.aborted ||
              (annotationId !== undefined &&
                (!("annotationId" in change) ||
                  change.annotationId !== annotationId))
            )
              return;
            if (mergeHistory.current.length) {
              void refreshAssignments();
              return;
            }
            if (loading) initialChanges.set(change.tagId, change);
            setAssigned((current) => applyChange(current, change));
          })
        );

        const [definitions, ids] = await Promise.all([
          platform.readTagStatus(controller.signal),
          readAssignments(controller.signal),
        ]);

        if (controller.signal.aborted) return;

        if (!receivedSnapshot) {
          setDeleting(definitions.deleting);
          setTags((current) => [
            ...definitions.tags,
            ...current.filter(
              (tag) => !definitions.tags.some((item) => item.id === tag.id)
            ),
          ]);
        }

        mergeHistory.current = retainTagMerges(
          mergeHistory.current,
          definitions.merging
        );
        if (!assignmentsRefreshed)
          setAssigned(
            new Set(
              resolveMergedTagIds(
                [...initialChanges.values()].reduce(applyChange, new Set(ids)),
                mergeHistory.current
              )
            )
          );
        loading = false;
        initialChanges.clear();
        setLoaded(true);
      } catch (error) {
        if (!controller.signal.aborted) {
          setFailed(true);
          pushError(error);
        }
      }
    })();

    return () => {
      live.current = false;
      controller.abort();
      cleanups.forEach((cleanup) => cleanup());
    };
  }, [entryId, annotationId, platform, pushError, readAssignments]);

  // The field is ready for the next name, unless the user has typed on.
  const finishName = () => {
    if (!query) return;
    setQuery((current) => (current === query ? "" : current));
    input.current?.focus();
  };

  /** Creates the typed tag unless `tag` is given, then saves the assignment. */
  const save = async (tag?: Tag, nextAssigned = true) => {
    if (readOnly || pending.current || !loaded) return;
    pending.current = true;
    setBusy(true);

    try {
      const chosen = tag ?? (await platform.createTag(query.trim()));
      // Creating the definition does not depend on the Inspector staying open.
      const change =
        annotationId !== undefined
          ? await platform.setAnnotationTag(
              entryId,
              annotationId,
              chosen.id,
              nextAssigned
            )
          : await platform.setEntryTag(entryId, chosen.id, nextAssigned);

      if (!live.current) return;
      if (
        !mergeHistory.current.some((merge) =>
          [merge.sourceId, merge.destinationId].includes(chosen.id)
        )
      ) {
        setTags((current) => [
          ...current.filter((item) => item.id !== chosen.id),
          chosen,
        ]);
      }
      if (mergeHistory.current.length) {
        const request = ++assignmentRequest.current;
        const ids = await readAssignments(new AbortController().signal);
        if (live.current && request === assignmentRequest.current)
          setAssigned(new Set(resolveMergedTagIds(ids, mergeHistory.current)));
      } else setAssigned((current) => applyChange(current, change));
      if (nextAssigned) finishName();
    } catch (error) {
      pushError(error);
    } finally {
      pending.current = false;
      if (live.current) setBusy(false);
    }
  };

  const comparison = tagNameComparison(query);

  const groups = groupTagsByFirstCharacter(
    tags.filter((tag) => tagNameComparison(tag.title).includes(comparison))
  );

  const canCreate =
    comparison &&
    !tags.some((tag) => tagNameComparison(tag.title) === comparison);

  const chosen = tagChosenByName(tags, query);
  const returnTag =
    chosen && !readOnly && !deleting.includes(chosen.id) ? chosen : undefined;

  // Return uses a tag that exists. Only Command-Return creates one.
  const handleKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Enter") return;
    // WebKit reports the Return that ends composition only as key code 229.
    if (event.nativeEvent.isComposing || event.keyCode === 229) return;
    if (event.altKey || event.ctrlKey || event.shiftKey) return;
    event.preventDefault();
    if (pending.current) return;
    if (event.metaKey && canCreate) void save();
    else if (
      returnTag &&
      (!event.metaKey || tagNameComparison(returnTag.title) === comparison)
    ) {
      if (assigned.has(returnTag.id)) finishName();
      else void save(returnTag);
    }
  };

  if (failed)
    return (
      <Box className={css.EntityTags} aria-busy={busy}>
        <Typography role="alert">Tags couldn’t be loaded.</Typography>
      </Box>
    );

  if (!loaded)
    return (
      <Box className={css.EntityTags} aria-busy={busy}>
        <Typography role="status">Loading tags…</Typography>
      </Box>
    );

  return (
    <Box className={css.EntityTags} aria-busy={busy}>
      <TextField
        data-testid="tag-search"
        className={cx(fields.Fields, css.FilterInput)}
        inputRef={input}
        placeholder="Find or create a tag"
        size="small"
        slotProps={{ htmlInput: TAG_NAME_INPUT }}
        value={query}
        onChange={(event) => setQuery(event.target.value)}
        onKeyDown={handleKeyDown}
      />

      <Box
        data-testid="annotation-tags"
        className={css.TagGroup}
        role="group"
        aria-label={
          annotationId !== undefined ? "Annotation tags" : "Article tags"
        }
      >
        {groups.map((group) => (
          <Fragment key={group.key}>
            <div className={css.GroupHeading}>
              {GROUP_LABELS[group.key] ?? group.key}
            </div>
            {group.tags.map((tag) => (
              <Chip
                key={tag.id}
                label={tag.title}
                component="button"
                type="button"
                clickable
                size="small"
                className={cx(
                  css.TagChip,
                  assigned.has(tag.id) && css.TagChipAssigned,
                  tag === returnTag &&
                    !assigned.has(tag.id) &&
                    css.TagChipReturn
                )}
                aria-pressed={assigned.has(tag.id)}
                color={assigned.has(tag.id) ? "primary" : "default"}
                variant={assigned.has(tag.id) ? "filled" : "outlined"}
                disabled={readOnly || busy || deleting.includes(tag.id)}
                onClick={() => void save(tag, !assigned.has(tag.id))}
                {...tagMenu.bind(tag, readOnly)}
              />
            ))}
          </Fragment>
        ))}
      </Box>

      {menuTag && (
        <TagActions
          key={menuTag.id}
          tag={tags.find((tag) => tag.id === menuTag.id) ?? menuTag}
          rowMenu={tagMenu}
          offerFavorite={false}
        />
      )}

      {!groups.length && (
        <Typography variant="body2">
          {tags.length ? "No matching tags." : "No tags yet."}
        </Typography>
      )}

      {canCreate && (
        <Button
          data-testid="create-tag"
          disabled={readOnly || busy}
          aria-keyshortcuts="Meta+Enter"
          onClick={() => void save()}
        >
          Create “{query.trim()}”
          <span aria-hidden className={css.Shortcut}>
            ⌘↩
          </span>
        </Button>
      )}

      {onShowTags && !readOnly && tags.length > 0 && (
        <div className={css.Help}>
          <p>
            Clicking a tag here adds or removes it for this{" "}
            {annotationId !== undefined ? "annotation" : "article"} only. To
            rename or delete a tag, right-click it in the sidebar and choose
            Edit.
          </p>
          <Button
            data-testid="show-tags-in-sidebar"
            size="small"
            onClick={onShowTags}
          >
            Show Tags in Sidebar
          </Button>
        </div>
      )}
    </Box>
  );
}
