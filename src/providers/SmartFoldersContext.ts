import { createContext, useContext } from "react";
import type { SmartFolder, SmartFolderEdit } from "../smartFolders";

/** `unavailable` means a saved Topic or Tag no longer resolves. */
export type SmartFolderStatus = {
  entryCount: number;
  unreadCount: number;
  savedCount: number;
  unavailable: boolean;
};

export type SmartFoldersContextValue = {
  folders: SmartFolder[];
  hasLoaded: boolean;
  status: ReadonlyMap<string, SmartFolderStatus>;
  /** `null` creates a folder; `undefined` means the editor is closed. */
  editing: SmartFolder | null | undefined;
  setEditing: (folder: SmartFolder | null | undefined) => void;
  editSmartFolder: (edit: SmartFolderEdit) => Promise<void>;
};

export const SmartFoldersContext = createContext<SmartFoldersContextValue>({
  folders: [],
  hasLoaded: false,
  status: new Map(),
  editing: undefined,
  setEditing: () => {},
  editSmartFolder: async () => {},
});

export const useSmartFolders = () => useContext(SmartFoldersContext);
