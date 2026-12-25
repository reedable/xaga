import { createContext, type Dispatch, type SetStateAction } from "react";
import type { Topic } from "../types";

export type TopicsContextType = {
  topics: Topic[];
  hasLoaded?: boolean;
  /** Derived from `topics` (those with `isFavorite`); the shared library favorite store owns membership. */
  favoriteTopicIds: string[];
  setTopics: Dispatch<SetStateAction<Topic[]>>;
};

const TopicsContext = createContext<TopicsContextType | null>(null);

export default TopicsContext;
