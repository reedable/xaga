import type { ListEntity } from "./types";

/** Whether a result must match every selected Topic or Tag, or at least one. */
export type SmartFolderMatch = "all" | "any";

export type SmartFolderCriteria = {
  topicIds: string[];
  tagIds: string[];
  topicMatch: SmartFolderMatch;
  tagMatch: SmartFolderMatch;
  readStatus: "read" | "unread" | null;
  colors: string[];
};

export type SmartFolder = {
  id: string;
  name: string;
  criteria: SmartFolderCriteria;
};

export type SmartFolderEdit =
  | { action: "create" | "save"; folder: SmartFolder }
  | { action: "delete"; id: string };

export type SmartFolderEvaluation = {
  entryCount: number;
  unreadCount: number;
  savedCount: number;
  entities: ListEntity[];
};

export const EMPTY_CRITERIA: SmartFolderCriteria = {
  topicIds: [],
  tagIds: [],
  topicMatch: "all",
  tagMatch: "all",
  readStatus: null,
  colors: [],
};

/** Saved identities that no longer resolve to a Topic or Tag. */
export function missingCriteria(
  folder: SmartFolder,
  topicIds: ReadonlySet<string>,
  tagIds: ReadonlySet<string>
) {
  return {
    topicIds: folder.criteria.topicIds.filter((id) => !topicIds.has(id)),
    tagIds: folder.criteria.tagIds.filter((id) => !tagIds.has(id)),
  };
}
