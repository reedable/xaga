import type { Site } from "../../types";
import EditShortcutDialog from "./EditShortcutDialog";

export default function EditSiteDialog({
  site,
  onClose,
}: {
  site: Site | null;
  onClose: () => void;
}) {
  return (
    <EditShortcutDialog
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
