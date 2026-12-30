import { useEmptyTrash } from "../../hooks/useEmptyTrash";
import { Button } from "../controls/Button";

export function EmptyTrashButton({
  readOnly,
  onDeleted,
}: {
  readOnly: boolean;
  onDeleted: (ids: string[]) => void;
}) {
  const { prepare, busy, dialog } = useEmptyTrash({ readOnly, onDeleted });
  return (
    <>
      <Button
        data-testid="empty-trash"
        variant="destructive"
        disabled={readOnly || busy}
        onClick={prepare}
      >
        Empty Trash…
      </Button>
      {dialog}
    </>
  );
}
