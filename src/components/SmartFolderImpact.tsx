import { Alert, AlertTitle } from "@mui/material";
import type { SmartFolder } from "../smartFolders";

/** Name the folders that stop working when a saved identity is retired. */
export default function SmartFolderImpact({
  folders,
}: {
  folders: SmartFolder[];
}) {
  if (!folders.length) return null;
  return (
    <Alert severity="warning" data-testid="smart-folder-impact" sx={{ mt: 2 }}>
      <AlertTitle>
        These Smart Folders will need new criteria before you can use them
        again:
      </AlertTitle>
      <ul>
        {folders.map((folder) => (
          <li key={folder.id}>{folder.name}</li>
        ))}
      </ul>
    </Alert>
  );
}
