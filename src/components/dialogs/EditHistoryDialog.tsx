import { historyPeriodId, type HistoryPeriod } from "../../readingHistory";
import EditFavoriteDialog from "./EditFavoriteDialog";

export default function EditHistoryDialog({
  period,
  title,
  onClose,
}: {
  /** Null while the dialog is closed. */
  period: HistoryPeriod | null;
  title: string;
  onClose: () => void;
}) {
  return (
    <EditFavoriteDialog
      collection={
        period && {
          name: title,
          target: { type: "history", id: historyPeriodId(period) },
        }
      }
      title="History Settings"
      nameLabel="Name"
      onClose={onClose}
    />
  );
}
