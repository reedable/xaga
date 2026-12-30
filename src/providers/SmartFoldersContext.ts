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
  /** Runs with the ID of the folder that the open editor creates. */
  onCreated?: (id: string) => Promise<void>;
  setEditing: (
    folder: SmartFolder | null | undefined,
    onCreated?: (id: string) => Promise<void>
  ) => void;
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
