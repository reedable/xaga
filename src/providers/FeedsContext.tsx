import {
  createContext,
  type Dispatch,
  type MutableRefObject,
  type RefObject,
  type SetStateAction,
} from "react";
import type { Feed } from "../types";

export type FeedsContextType = {
  error: unknown;
  loading: boolean;
  loadingFeedIds: Set<string>;
  /** A refresh of every feed is in flight, started from any Refresh button. */
  refreshing: boolean;
  /** Whether a refresh is in flight, readable before the next render. */
  refreshingRef: MutableRefObject<boolean>;
  /**
   * Aborts when the app's feeds close, not when a button's component unmounts:
   * a refresh outlives the Sidebar or List View button that started it.
   */
  refreshAbortRef: RefObject<AbortController>;
  feeds: Feed[];
  hasLoaded?: boolean;
  /** Derived from `feeds` (those with `isFavorite`); the shared library favorite store owns membership. */
  favoriteFeedIds: Feed["id"][];
  setError: Dispatch<SetStateAction<unknown>>;
  setLoading: Dispatch<SetStateAction<boolean>>;
  setLoadingSet: Dispatch<SetStateAction<Set<string>>>;
  setRefreshing: Dispatch<SetStateAction<boolean>>;
  setFeeds: Dispatch<SetStateAction<Feed[]>>;
  setFeedFavorite: (id: Feed["id"], favorited: boolean) => void;
};

const FeedsContext = createContext<FeedsContextType | null>(null);

export default FeedsContext;
