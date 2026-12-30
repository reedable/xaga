import { useClearImported } from "../../hooks/useClearImported";
import { Button } from "../controls/Button";

export function ClearImportedButton({
  readOnly,
  listedIds,
}: {
  readOnly: boolean;
  /** The articles in the open list. */
  listedIds: () => string[];
}) {
  const { prepare, busy, dialog } = useClearImported({
    readOnly,
    listIds: listedIds,
  });
  return (
    <>
      <Button
        data-testid="clear-imported"
        disabled={readOnly || busy}
        onClick={() => void prepare()}
      >
        Clear All Imported…
      </Button>
      {dialog}
    </>
  );
}
