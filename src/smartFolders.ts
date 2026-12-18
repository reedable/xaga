import type { ListEntity } from "./types";

export type SmartFolderCriteria = {
  topicIds: string[];
  tagIds: string[];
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
  unreadCount: number;
  savedCount: number;
  entities: ListEntity[];
};

export const EMPTY_CRITERIA: SmartFolderCriteria = {
  topicIds: [],
  tagIds: [],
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
