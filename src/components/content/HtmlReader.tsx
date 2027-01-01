import { useCommentEditor } from "./useCommentEditor";
import { errorCode } from "../../platform/errors";
import { useCallback, useEffect, useRef, useState } from "react";
import { v4 as uuidv4 } from "uuid";
import { isCaptureMode } from "../../platform/captureMode";

import type { SwipeDirection } from "../../hooks/useSwipe";
import { useAppearance } from "../../hooks/useAppearance";
import { useErrorSink } from "../../hooks/useErrorSink";
import { useEvents } from "../../hooks/useEvents";
import { useLibraryReadOnly } from "../../hooks/useLibraryReadOnly";
import {
  authorCredit,
  CONTEXT_MENU,
  SWIPE,
  FIND_CLEAR,
  FIND_IN_PAGE,
  FIND_NAVIGATE,
  FIND_OPEN,
  FIND_RESULT,
  READER_ESCAPE,
  HIGHLIGHT_CLICKED,
  OPEN_LINK_URL,
  SCROLL_TO_ANNOTATION,
  SELECTION_CLEARED,
  SELECTION_MADE,
  SET_ACCENT,
  SET_AUTHORS,
} from "../../text/buildEntryHtml";
import type { Annotation } from "../../types";
import type { RowContextMenu } from "../sidebar/useRowContextMenu";
import cx from "../../utils/cx";
import Logger from "../../utils/Logger";
import { AnnotationTooltip } from "./AnnotationTooltip";
import { FindBar } from "./FindBar";
import css from "./HtmlReader.module.css";

let captureAnnotationSequence = 0;
function createAnnotationId() {
  return isCaptureMode
    ? `capture-annotation-${++captureAnnotationSequence}`
    : uuidv4();
}

export interface HtmlReaderSelectionRect {
  top: number;
  left: number;
  width: number;
  height: number;
}

interface TooltipState {
  annotationId: string;
  color: string | null;
  comment?: string | null;
  text: string[];
  occurrence: number[];
  position: { x: number; y: number };
}

interface HtmlReaderProps {
  readOnly?: boolean;
  annotations?: Annotation[];
  className?: string;
  entryId?: string;
  html: string;
  /** Author names, which may arrive after `html`. */
  authors?: string[];
  annotationId?: string;
  onOpenInspector?: (
    annotation: Pick<Annotation, "id" | "reference">,
    opener?: HTMLElement
  ) => void;
  inspectedAnnotationId?: string;
  /** A secondary click where the system has no menu of its own for the content. */
  onContextMenu?: RowContextMenu["open"];
  onSwipe?: (direction: SwipeDirection) => void;
  onClickLink?: (url: string) => void; //outgoing links in the html content
  onSaveAnnotation?: (
    annotation: Omit<Annotation, "createdAt" | "updatedAt" | "__kind">
  ) => Promise<void>;
  onReplaceAnnotation?: (
    oldId: string,
    annotation: Omit<Annotation, "createdAt" | "updatedAt" | "__kind">
  ) => Promise<void> | void;
  onDeleteAnnotation?: (
    annotation: Pick<Annotation, "id" | "reference">
  ) => Promise<void> | void;
}

export function HtmlReader({
  readOnly = false,
  annotations,
  className,
  entryId,
  html,
  authors,
  annotationId,
  onOpenInspector,
  inspectedAnnotationId,
  onContextMenu,
  onSwipe,
  onClickLink,
  onSaveAnnotation,
  onReplaceAnnotation,
  onDeleteAnnotation,
}: HtmlReaderProps) {
  const { onFind, onAnnotationDeleted, onAnnotationReplaced } = useEvents();
  const { pushError } = useErrorSink();
  const savingTooltip = useRef(false);
  const openingInspector = useRef(false);
  const { themeMode, systemAccent } = useAppearance();
  const libraryReadOnly = useLibraryReadOnly();
  const isLibraryReadOnly = libraryReadOnly || readOnly;
  const iframeRef = useRef<HTMLIFrameElement>(null);
  const [tooltip, setTooltip] = useState<TooltipState | null>(null);
  const tooltipAnnotationId = tooltip?.annotationId;
  const savedComment = annotations?.find(
    ({ id }) => id === tooltipAnnotationId
  )?.comment;
  const comment = useCommentEditor(
    tooltip?.color ? entryId : undefined,
    tooltipAnnotationId,
    tooltip?.comment ?? "",
    isLibraryReadOnly,
    (article) => {
      const saved = article.annotations.find(
        ({ id }) => id === tooltipAnnotationId
      );
      if (saved)
        setTooltip((current) =>
          current?.annotationId === saved.id
            ? { ...current, comment: saved.comment }
            : current
        );
    }
  );
  useEffect(() => {
    if (savedComment === undefined) return;
    setTooltip((current) =>
      current &&
      current.annotationId === tooltipAnnotationId &&
      current.comment !== savedComment
        ? { ...current, comment: savedComment }
        : current
    );
  }, [savedComment, tooltipAnnotationId]);
  const [findOpen, setFindOpen] = useState(false);
  const [findQuery, setFindQuery] = useState("");
  const [findResult, setFindResult] = useState<{
    total: number;
    current: number;
  } | null>(null);

  /** Convert iframe-local rect to fixed viewport coords, positioned below selection. */
  const toViewportPosition = useCallback((rect: HtmlReaderSelectionRect) => {
    const iframeBounds = iframeRef.current?.getBoundingClientRect();
    if (!iframeBounds) return { x: rect.left, y: rect.top + rect.height + 6 };
    return {
      x: iframeBounds.left + rect.left,
      y: iframeBounds.top + rect.top + rect.height + 6,
    };
  }, []);

  const handleSelectionMade = useCallback(
    (texts: string[], occurrences: number[], rect: HtmlReaderSelectionRect) => {
      // Annotation UI is unavailable until the Entry exists.
      if (!entryId) return;
      // Read-only instance: creating annotations is a library write; don't offer it.
      // (Backend refuses with E_READ_ONLY regardless — this is the affordance layer.)
      if (isLibraryReadOnly) return;
      setTooltip({
        annotationId: createAnnotationId(),
        text: texts,
        occurrence: occurrences,
        color: null,
        position: toViewportPosition(rect),
      });
    },
    [entryId, isLibraryReadOnly, toViewportPosition]
  );

  const handleClickHighlight = useCallback(
    (annotationId: string, _text: string, rect: HtmlReaderSelectionRect) => {
      if (!entryId) return;
      const ann = annotations?.find((a) => a.id === annotationId);
      if (!ann) return;
      setTooltip({
        text: ann.text,
        annotationId,
        comment: ann.comment,
        color: ann.color,
        occurrence: ann.occurrence,
        position: toViewportPosition(rect),
      });
    },
    [annotations, entryId, toViewportPosition]
  );

  const handleChangeTooltip = useCallback(
    async (color: string | null, draft: string) => {
      if (!tooltip || !entryId || isLibraryReadOnly || savingTooltip.current)
        return;
      savingTooltip.current = true;
      try {
        // A color change on an already-saved annotation (tooltip.color non-null) is
        // delete/create, not an update: the annotation is replaced under a new id —
        // color is part of its identity — so a crash-stranded change is visible to the
        // backend's id-set diffs. First save of a fresh selection keeps the minted id.
        const isRecolor =
          color !== null && tooltip.color !== null && color !== tooltip.color;
        const id = isRecolor ? createAnnotationId() : tooltip.annotationId;

        if (isRecolor) {
          if (!(await comment.commit())) return;
          await onReplaceAnnotation?.(tooltip.annotationId, {
            id,
            title: tooltip.text.join(" "),
            reference: entryId,
            text: tooltip.text,
            occurrence: tooltip.occurrence,
            color: color as string,
            comment: draft || null,
          });
        } else if (color !== null && color !== tooltip.color) {
          await onSaveAnnotation?.({
            id,
            title: tooltip.text.join(" "),
            reference: entryId,
            text: tooltip.text,
            occurrence: tooltip.occurrence,
            color,
            comment: draft || null,
          });
        } else if (color === null && tooltip.color !== null) {
          await onDeleteAnnotation?.({
            id: tooltip.annotationId,
            reference: entryId,
          });
        }

        if (tooltip.occurrence.length > 0) {
          iframeRef.current?.contentWindow?.postMessage(
            { type: "remove-highlight", annotationId: tooltip.annotationId },
            "*"
          );
          if (color !== null) {
            iframeRef.current?.contentWindow?.postMessage(
              {
                type: "apply-highlights",
                annotations: [
                  {
                    id,
                    text: tooltip.text,
                    occurrence: tooltip.occurrence,
                    color,
                    comment: draft || null,
                  },
                ],
              },
              "*"
            );
          }
        }

        setTooltip((prev) =>
          prev?.annotationId === tooltip.annotationId
            ? { ...prev, annotationId: id, color, comment: draft || null }
            : prev
        );
      } catch (error) {
        if (errorCode(error) === "entry:external-edit") {
          setTooltip((current) =>
            current?.annotationId === tooltip?.annotationId ? null : current
          );
        }
        pushError(error);
      } finally {
        savingTooltip.current = false;
      }
    },
    [
      isLibraryReadOnly,
      pushError,
      tooltip,
      onSaveAnnotation,
      onReplaceAnnotation,
      onDeleteAnnotation,
      entryId,
      comment,
    ]
  );

  const saveTooltip = useCallback(
    async (close: boolean) => {
      if (savingTooltip.current) return false;
      savingTooltip.current = true;
      try {
        if (!(await comment.commit())) return false;
        if (close)
          setTooltip((current) =>
            current?.annotationId === tooltip?.annotationId ? null : current
          );
        return true;
      } catch (error) {
        if (errorCode(error) === "entry:external-edit") {
          setTooltip((current) =>
            current?.annotationId === tooltip?.annotationId ? null : current
          );
        }
        pushError(error);
        return false;
      } finally {
        savingTooltip.current = false;
      }
    },
    [comment, tooltip, pushError]
  );

  const handleCloseTooltip = useCallback(() => {
    if (
      openingInspector.current ||
      (tooltip && inspectedAnnotationId === tooltip.annotationId)
    )
      return Promise.resolve(false);
    return saveTooltip(true);
  }, [tooltip, inspectedAnnotationId, saveTooltip]);

  const handleOpenInspector = useCallback(
    async (opener: HTMLButtonElement) => {
      if (!tooltip || !entryId || !tooltip.color || openingInspector.current)
        return;
      const target = { id: tooltip.annotationId, reference: entryId };
      openingInspector.current = true;
      try {
        if (await saveTooltip(false)) onOpenInspector?.(target, opener);
      } finally {
        openingInspector.current = false;
      }
    },
    [tooltip, entryId, saveTooltip, onOpenInspector]
  );

  useEffect(
    () =>
      onAnnotationDeleted((id) => {
        setTooltip((current) =>
          current?.annotationId === id ? null : current
        );
      }),
    [onAnnotationDeleted]
  );

  useEffect(
    () =>
      onAnnotationReplaced(({ oldId, entity }) => {
        setTooltip((current) =>
          current?.annotationId === oldId
            ? {
                ...current,
                annotationId: entity.id,
                color: entity.color ?? current.color,
              }
            : current
        );
      }),
    [onAnnotationReplaced]
  );

  // Sent as a message so a new accent keeps the document and reading position.
  const sendAccent = useCallback(() => {
    iframeRef.current?.contentWindow?.postMessage(
      { type: SET_ACCENT, accent: systemAccent },
      "*"
    );
  }, [systemAccent]);
  useEffect(sendAccent, [sendAccent]);

  // Sent as a message for the same reason. A document already showing its
  // authors ignores it.
  const credit = authorCredit(authors ?? []);
  const sendAuthors = useCallback(() => {
    if (!credit) return;
    iframeRef.current?.contentWindow?.postMessage(
      { type: SET_AUTHORS, credit },
      "*"
    );
  }, [credit]);
  useEffect(sendAuthors, [sendAuthors]);

  const handleIframeLoad = useCallback(() => {
    sendAccent();
    sendAuthors();
    if (annotations?.length) {
      iframeRef.current?.contentWindow?.postMessage(
        { type: "apply-highlights", annotations },
        "*"
      );
    }
    if (annotationId) {
      iframeRef.current?.contentWindow?.postMessage(
        { type: SCROLL_TO_ANNOTATION, annotationId },
        "*"
      );
    }
    if (findOpen && findQuery) {
      iframeRef.current?.contentWindow?.postMessage(
        { type: FIND_IN_PAGE, query: findQuery },
        "*"
      );
    }
  }, [annotations, annotationId, findOpen, findQuery, sendAccent, sendAuthors]);

  const handleFindClose = useCallback(() => {
    setFindOpen(false);
    setFindQuery("");
    setFindResult(null);
    iframeRef.current?.contentWindow?.postMessage({ type: FIND_CLEAR }, "*");
  }, []);

  const handleFindNavigate = useCallback((direction: 1 | -1) => {
    iframeRef.current?.contentWindow?.postMessage(
      { type: FIND_NAVIGATE, direction },
      "*"
    );
  }, []);

  // Send updated query to iframe whenever it changes while find bar is open.
  useEffect(() => {
    if (!findOpen) return;
    iframeRef.current?.contentWindow?.postMessage(
      { type: FIND_IN_PAGE, query: findQuery },
      "*"
    );
  }, [findQuery, findOpen]);

  // Saved edits can originate in the Inspector as well as the tooltip. Update
  // passage marks in the existing document so reading position is retained.
  const previousAnnotations = useRef<Annotation[]>([]);
  useEffect(() => {
    const previous = previousAnnotations.current;
    const current = annotations ?? [];
    const changed = current.filter(
      (annotation) =>
        !previous.some((old) => old.id === annotation.id && old === annotation)
    );
    const removed = previous.filter(
      (old) => !current.some((annotation) => annotation.id === old.id)
    );
    const frame = iframeRef.current?.contentWindow;
    for (const annotation of [...removed, ...changed])
      frame?.postMessage(
        { type: "remove-highlight", annotationId: annotation.id },
        "*"
      );
    if (changed.length)
      frame?.postMessage(
        {
          type: "apply-highlights",
          annotations: changed,
        },
        "*"
      );
    previousAnnotations.current = current;
  }, [annotations]);

  // Reveal the annotation when it changes within an already-loaded article. The
  // initial load is handled by handleIframeLoad; a pre-load run here is a
  // harmless no-op (the message is dropped before the iframe doc is ready).
  useEffect(() => {
    if (!annotationId) return;
    iframeRef.current?.contentWindow?.postMessage(
      { type: SCROLL_TO_ANNOTATION, annotationId },
      "*"
    );
  }, [annotationId]);

  // Clear stale result count when switching to a different entry.
  useEffect(() => {
    (async () => setFindResult(null))();
  }, [entryId]);

  // Edit → Find… menu item (Cmd-F).
  useEffect(() => onFind(() => setFindOpen(true)), [onFind]);

  // Navigate via location.replace, never by setting src: loading an iframe
  // through src leaves it an about:blank → document history pair that WebKit
  // counts in the webview's joint session history, so Back first un-navigates
  // the iframe (blanking the content) before it moves the router. replace()
  // creates no entry and is one of the few cross-origin-permitted operations,
  // so it works on the sandboxed (opaque-origin) frame.
  useEffect(() => {
    const blob = new Blob([html], { type: "text/html" });
    const url = URL.createObjectURL(blob);
    iframeRef.current?.contentWindow?.location.replace(url);
    return () => URL.revokeObjectURL(url);
  }, [html]);

  useEffect(() => {
    function handleMessage(e: MessageEvent) {
      const log = Logger.getLogger("handleMessage");

      // Only accept messages from our own reader iframe. See
      // docs/architecture/security/handling_persisted_content.md, "Rendering,"
      // for the spoofing this guards against.
      if (e.source !== iframeRef.current?.contentWindow) return;

      log.log("handleMessage", e.data);

      const msg = e.data;
      if (!msg?.type) return;

      switch (msg.type) {
        case OPEN_LINK_URL:
          setTooltip(null);
          if (msg.url) onClickLink?.(msg.url);
          break;
        case SELECTION_MADE:
          handleSelectionMade(
            msg.texts as string[],
            msg.occurrences as number[],
            msg.rect as HtmlReaderSelectionRect
          );
          break;
        case SELECTION_CLEARED:
          // Closing the tooltip commits a pending comment.
          handleCloseTooltip();
          break;
        case HIGHLIGHT_CLICKED:
          handleClickHighlight(
            msg.annotationId,
            msg.text,
            msg.rect as HtmlReaderSelectionRect
          );
          break;
        case CONTEXT_MENU: {
          const iframe = iframeRef.current;
          if (!iframe) break;
          const { left, top } = iframe.getBoundingClientRect();
          onContextMenu?.({
            value: undefined,
            position: { left: left + msg.x, top: top + msg.y },
            focus: iframe,
          });
          break;
        }
        case SWIPE:
          if (msg.direction === "left" || msg.direction === "right")
            onSwipe?.(msg.direction);
          break;
        case FIND_OPEN:
          setFindOpen(true);
          break;
        case FIND_RESULT:
          setFindResult({
            total: msg.total as number,
            current: msg.current as number,
          });
          break;
        case READER_ESCAPE:
          if (findOpen) handleFindClose();
          else if (tooltip) void handleCloseTooltip();
          else
            iframeRef.current?.dispatchEvent(
              new KeyboardEvent("keydown", { key: "Escape", bubbles: true })
            );
          break;
        case FIND_CLEAR:
          setFindOpen(false);
          setFindQuery("");
          setFindResult(null);
          break;
      }
    }

    window.addEventListener("message", handleMessage);
    return () => window.removeEventListener("message", handleMessage);
  }, [
    onClickLink,
    onContextMenu,
    onSwipe,
    handleSelectionMade,
    handleClickHighlight,
    handleCloseTooltip,
    handleFindClose,
    findOpen,
    tooltip,
  ]);

  return (
    <div className={cx(css.HtmlReader, className)}>
      <iframe
        ref={iframeRef}
        onLoad={handleIframeLoad}
        sandbox="allow-scripts"
        allow="autoplay 'none'"
        data-testid="entry-reader"
        aria-label="Entry reader"
        style={{ colorScheme: themeMode }}
      />

      {findOpen && (
        <FindBar
          query={findQuery}
          current={findResult?.current ?? 0}
          total={findResult?.total ?? 0}
          onChange={setFindQuery}
          onNavigate={handleFindNavigate}
          onClose={handleFindClose}
        />
      )}

      {tooltip && (
        <AnnotationTooltip
          position={tooltip.position}
          text={tooltip.text}
          color={tooltip.color}
          comment={comment.field}
          onChange={handleChangeTooltip}
          onClose={handleCloseTooltip}
          onOpenInspector={handleOpenInspector}
          inspectorOpen={inspectedAnnotationId === tooltip.annotationId}
        />
      )}
    </div>
  );
}
