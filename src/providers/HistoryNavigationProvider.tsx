import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useLocation, useNavigate, useNavigationType } from "react-router-dom";
import { useErrorSink } from "../hooks/useErrorSink";
import { useLibraryReadOnly } from "../hooks/useLibraryReadOnly";
import { useReadingHistory } from "../hooks/useReadingHistory";
import { usePlatform } from "../platform/Platform";
import type {
  HistoryDestination,
  HistoryNavigationEdit,
  HistoryNavigationPosition,
} from "../readingHistory";
import type { HtmlReaderView, NavigationState } from "../types";
import { useNavigationState } from "./NavigationContext";
import { ALL_ENTITIES } from "../Shortcuts";
import { HistoryNavigationContext } from "./HistoryNavigationContext";

const empty = { current: 0, last: 0 };

/** The article open now, as last saved. */
type RecordedOpening = {
  opening: number;
  route: HistoryDestination;
  /**
   * The visits recorded for it: one when it opened and one for each change of view.
   * An article opened from History records none.
   */
  visits: string[];
  /** The view of the latest visit. */
  visitView?: HtmlReaderView;
};

const visitKey = (entryId: string, visitedAt: string) =>
  JSON.stringify([entryId, visitedAt]);

function destination(
  state: NavigationState,
  entryId = state.entryId
): HistoryDestination {
  return {
    entryId,
    annotationId: state.annotationId,
    openingFeedId: state.openingFeedId,
    articleScopeId: state.articleScopeId,
    feedId: state.feedId,
    topicId: state.topicId,
    siteHostname: state.siteHostname,
    shortcutId: state.shortcutId,
    tagIds: state.tagIds,
    historyPeriod: state.historyPeriod,
    articleView: entryId ? state.articleView : undefined,
    openedFromHistory: state.openingOrigin === "history",
  };
}

export function HistoryNavigationProvider({
  children,
}: {
  children: ReactNode;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const { enabled, years } = useReadingHistory();
  const readOnly = useLibraryReadOnly();
  const location = useLocation();
  const { state, selectCollectionState } = useNavigationState();
  useEffect(() => {
    if (!enabled && state.historyPeriod) {
      selectCollectionState({
        ...state,
        historyPeriod: undefined,
        shortcutId: ALL_ENTITIES.id,
      });
    }
  }, [enabled, selectCollectionState, state]);
  const navigationType = useNavigationType();
  const navigate = useNavigate();
  const [position, setPosition] = useState(empty);
  const [exhausted, setExhausted] = useState<boolean>();
  const [visitRevision, setVisitRevision] = useState(0);
  const recorded = useRef<RecordedOpening | undefined>(undefined);
  // The latest view of each visit's opening. A displayed History list keeps its rows,
  // so it can still show a visit from before the view changed.
  const visitViews = useRef(new Map<string, HtmlReaderView>());
  const lastLocation = useRef<
    { key: string; state: NavigationState | null } | undefined
  >(undefined);
  const cursor = useRef<HistoryNavigationPosition>(empty);
  const generation = useRef(0);
  const replay = useRef(0);
  const moving = useRef(false);
  const writes = useRef(Promise.resolve());
  const invalidate = useCallback(() => ++generation.current, []);

  const publish = useCallback((value: HistoryNavigationPosition) => {
    cursor.current = value;
    setPosition(value);
    setExhausted(undefined);
  }, []);

  useEffect(() => {
    const revision = invalidate();
    recorded.current = undefined;
    visitViews.current.clear();
    if (!enabled) return;
    const subscribed = platform.onReadingHistoryCleared(() => {
      invalidate();
      recorded.current = undefined;
      visitViews.current.clear();
      publish(empty);
      setVisitRevision((value) => value + 1);
    });
    void subscribed
      .then(async () => {
        if (revision !== generation.current) return;
        const saved = await platform.getHistoryNavigation();
        if (revision === generation.current) publish(saved);
      })
      .catch(pushError);
    return () => {
      invalidate();
      void subscribed.then((dispose) => dispose()).catch(pushError);
    };
  }, [enabled, platform, publish, pushError, invalidate]);

  // Run history writes one at a time, so a change of view follows the first visit.
  const enqueueWrite = useCallback(
    (write: (isCurrent: () => boolean) => Promise<void>) => {
      if (!enabled || readOnly) return;
      const revision = generation.current;
      const isCurrent = () => revision === generation.current;
      writes.current = writes.current
        .then(async () => {
          if (isCurrent()) await write(isCurrent);
        })
        .catch(pushError);
    },
    [enabled, pushError, readOnly]
  );

  const rememberVisit = useCallback(
    (
      opening: RecordedOpening,
      entryId: string,
      visitedAt: string,
      view: HtmlReaderView | undefined
    ) => {
      opening.visits.push(visitedAt);
      opening.visitView = view;
      if (!view) return;
      for (const visit of opening.visits)
        visitViews.current.set(visitKey(entryId, visit), view);
    },
    []
  );

  const save = useCallback(
    (
      edit: Extract<HistoryNavigationEdit, { action: "save" }>,
      opening?: RecordedOpening
    ) =>
      enqueueWrite(async (isCurrent) => {
        const { entryId, articleView } = edit.destination;
        const viewChanged =
          !!opening?.visits.length &&
          !!articleView &&
          articleView !== opening.visitView;
        const result = await platform.editHistoryNavigation({
          ...edit,
          recordVisit: edit.recordVisit || viewChanged,
        });
        if (!result) return;
        const { current, last, visitedAt } = result;
        if (visitedAt) setVisitRevision((value) => value + 1);
        if (!isCurrent()) return;
        if (opening && entryId && visitedAt)
          rememberVisit(opening, entryId, visitedAt, articleView);
        publish({ current, last });
      }),
    [enqueueWrite, platform, publish, rememberVisit]
  );

  const findVisitView = useCallback(
    (entryId: string, visitedAt: string) =>
      visitViews.current.get(visitKey(entryId, visitedAt)),
    []
  );

  const opened = useCallback(
    (state: NavigationState, entryId: string, shownView?: HtmlReaderView) => {
      if (!enabled || state.openingRevision === undefined) return;
      const ordinary = state.openingOrigin === "ordinary";
      if (state.localHistoryReplay) {
        // The destination is already saved, but returning to it is a new visit.
        const opening = recorded.current;
        if (ordinary && opening?.opening === state.openingRevision)
          enqueueWrite(async (isCurrent) => {
            const view = opening.route.articleView ?? shownView;
            const visitedAt = await platform.recordHistoryVisit(entryId, view);
            if (visitedAt && isCurrent())
              rememberVisit(opening, entryId, visitedAt, view);
          });
        return;
      }
      if (recorded.current?.opening === state.openingRevision) return;
      const opening: RecordedOpening = {
        opening: state.openingRevision,
        // The view shown is recorded on the route next, which is not a change of view.
        route: destination(
          { ...state, articleView: state.articleView ?? shownView },
          entryId
        ),
        visits: [],
      };
      recorded.current = opening;
      save(
        {
          action: "save",
          destination: opening.route,
          replace: false,
          recordVisit: ordinary,
        },
        opening
      );
    },
    [enabled, enqueueWrite, platform, rememberVisit, save]
  );

  // Tag navigation creates router destinations without opening an article.
  // Replacements apply to the last successfully saved article or tag route.
  useEffect(() => {
    if (lastLocation.current?.key === location.key) return;
    const previous = lastLocation.current?.state;
    const state = location.state as NavigationState | null;
    lastLocation.current = { key: location.key, state };
    if (!enabled || !state || navigationType === "POP") return;
    if (
      state.entryId &&
      state.openingRevision === recorded.current?.opening &&
      recorded.current
    ) {
      const route = destination(state);
      if (JSON.stringify(route) !== JSON.stringify(recorded.current.route)) {
        recorded.current.route = route;
        save(
          {
            action: "save",
            destination: route,
            replace: navigationType === "REPLACE",
          },
          recorded.current
        );
      }
    } else if (
      !state.localHistoryReplay &&
      !state.entryId &&
      !state.url &&
      state.tagIds !== undefined &&
      (navigationType === "PUSH" ||
        (!previous?.entryId &&
          previous?.tagIds !== undefined &&
          JSON.stringify(previous.tagIds) !== JSON.stringify(state.tagIds)))
    ) {
      save({
        action: "save",
        destination: destination(state),
        replace: navigationType === "REPLACE",
      });
    }
  }, [enabled, location.key, location.state, navigationType, save]);

  const go = useCallback(
    async (forward: boolean) => {
      if (!enabled || moving.current) return;
      moving.current = true;
      const revision = generation.current;
      try {
        await writes.current;
        if (revision !== generation.current) return;
        const target = await platform.findHistoryDestination(
          cursor.current.current,
          forward
        );
        if (revision !== generation.current) return;
        if (!target) {
          setExhausted(forward);
          return;
        }
        const value = readOnly
          ? { ...cursor.current, current: target.index }
          : await platform.editHistoryNavigation({
              action: "move",
              index: target.index,
            });
        if (!value || revision !== generation.current) return;
        publish(value);
        const { openedFromHistory, ...route } = target.route;
        const opening = --replay.current;
        const state: NavigationState = {
          ...route,
          url: target.url ?? undefined,
          openingOrigin: openedFromHistory ? "history" : "ordinary",
          openingRevision: opening,
          localHistoryReplay: true,
        };
        // This destination is already saved, so a view switched before the
        // article finishes opening can update it.
        recorded.current = { opening, route: destination(state), visits: [] };
        await navigate("/", { replace: true, state });
      } catch (error) {
        pushError(error);
      } finally {
        moving.current = false;
      }
    },
    [enabled, navigate, platform, publish, pushError, readOnly]
  );

  const value = useMemo(
    () => ({
      enabled,
      years,
      visitRevision,
      canGoBack: position.current > 1 && exhausted !== false,
      canGoForward: position.current < position.last && exhausted !== true,
      go,
      opened,
      findVisitView,
    }),
    [
      enabled,
      years,
      visitRevision,
      position,
      exhausted,
      go,
      opened,
      findVisitView,
    ]
  );
  return (
    <HistoryNavigationContext.Provider value={value}>
      {children}
    </HistoryNavigationContext.Provider>
  );
}
