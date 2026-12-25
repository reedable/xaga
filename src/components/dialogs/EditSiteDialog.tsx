import type { Site } from "../../types";
import EditFavoriteDialog from "./EditFavoriteDialog";

export default function EditSiteDialog({
  site,
  onClose,
}: {
  site: Site | null;
  onClose: () => void;
}) {
  return (
    <EditFavoriteDialog
      collection={
        site && {
          name: site.id,
          target: { type: "site", hostname: site.id },
        }
      }
      title="Site Settings"
      nameLabel="Hostname"
      onClose={onClose}
    />
  );
}
