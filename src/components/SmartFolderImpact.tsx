import { Alert, AlertTitle } from "@mui/material";
import type { SmartFolder } from "../smartFolders";

/** What happens to the folders' Tag criteria when a Tag is retired. */
export type TagRetirement =
  | { kind: "delete"; tagId: string; tagName: string }
  | { kind: "merge"; tagId: string; survivorName: string };

/** True when removing the Tag leaves the folder with no criterion of any kind. */
function leavesNoCriteria(folder: SmartFolder, tagId: string) {
  const { topicIds, tagIds, readStatus, colors, documentType, dateRange } =
    folder.criteria;
  return (
    !topicIds.length &&
    tagIds.every((id) => id === tagId) &&
    !readStatus &&
    !colors.length &&
    !documentType &&
    !dateRange
  );
}

function FolderList({ folders }: { folders: SmartFolder[] }) {
  return (
    <ul>
      {folders.map((folder) => (
        <li key={folder.id}>{folder.name}</li>
      ))}
    </ul>
  );
}

/**
 * Name the Smart Folders a retired identity affects. A Tag is removed from, or
 * replaced in, their criteria. A Topic leaves them needing new criteria.
 */
export default function SmartFolderImpact({
  folders,
  retirement,
}: {
  folders: SmartFolder[];
  retirement?: TagRetirement;
}) {
  if (!folders.length) return null;
  if (!retirement) {
    return (
      <Alert
        severity="warning"
        data-testid="smart-folder-impact"
        sx={{ mt: 2 }}
      >
        <AlertTitle>
          These Smart Folders will need new criteria before you can use them
          again:
        </AlertTitle>
        <FolderList folders={folders} />
      </Alert>
    );
  }
  const emptied =
    retirement.kind === "delete"
      ? folders.filter((folder) => leavesNoCriteria(folder, retirement.tagId))
      : [];
  return (
    <Alert severity="warning" data-testid="smart-folder-impact" sx={{ mt: 2 }}>
      <AlertTitle>
        {retirement.kind === "delete"
          ? `These Smart Folders will no longer use “${retirement.tagName}”:`
          : `These Smart Folders will use the merged tag “${retirement.survivorName}”:`}
      </AlertTitle>
      <FolderList folders={folders} />
      {emptied.length > 0 && (
        <div data-testid="smart-folder-emptied">
          These Smart Folders will have no criteria left, so they will list
          every article and annotation:
          <FolderList folders={emptied} />
        </div>
      )}
    </Alert>
  );
}
