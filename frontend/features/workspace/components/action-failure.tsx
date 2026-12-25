import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { staleVersion } from "@/components/shared/messages";
import { Button } from "@/components/ui/button";
import { isStale } from "../api/use-people";

export function ActionFailure({
  error,
  unconfirmed,
  onReload,
  children,
}: {
  error: Error;
  // As in `SaveFailure`.
  unconfirmed?: string;
  onReload: () => void;
  children?: React.ReactNode;
}) {
  return (
    <div ref={focusOnMount} data-slot="save-failure" tabIndex={-1}>
      <FormAlert>
        {isStale(error) ? (
          <>
            <p>{staleVersion}</p>
            <Button type="button" variant="outline" className="mt-2 h-11 text-foreground md:h-9" onClick={onReload}>
              Recarregar
            </Button>
          </>
        ) : (
          <>
            {unconfirmed && isUnconfirmed(error) ? unconfirmed : failureText(error)}
            {children}
          </>
        )}
      </FormAlert>
    </div>
  );
}
