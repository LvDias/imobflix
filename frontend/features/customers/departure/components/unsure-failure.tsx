import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { SaveFailure } from "@/components/shared/save-failure";

// A lost answer may have been recorded: `unsure` says so, in the same words as when the sheet is closed.
export function UnsureFailure({ error, unsure }: { error: Error; unsure: string }) {
  if (!isUnconfirmed(error)) return <SaveFailure error={error} />;
  return (
    <div ref={focusOnMount} tabIndex={-1}>
      <FormAlert>{unsure}</FormAlert>
    </div>
  );
}
