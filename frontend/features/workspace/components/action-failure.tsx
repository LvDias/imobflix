import { failureText } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { staleVersion } from "@/components/shared/messages";
import { Button } from "@/components/ui/button";
import { isStale } from "../api/use-people";

export function ActionFailure({
  error,
  onReload,
  children,
}: {
  error: Error;
  onReload: () => void;
  children?: React.ReactNode;
}) {
  if (!isStale(error)) {
    return (
      <div data-slot="save-failure" tabIndex={-1}>
        <FormAlert>
          {failureText(error)}
          {children}
        </FormAlert>
      </div>
    );
  }
  return (
    <div data-slot="save-failure" tabIndex={-1}>
      <FormAlert>
        <p>{staleVersion}</p>
        <Button type="button" variant="outline" className="mt-2 h-11 text-foreground md:h-9" onClick={onReload}>
          Recarregar
        </Button>
      </FormAlert>
    </div>
  );
}
