import { failureText } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { staleVersion } from "@/components/shared/messages";
import { Button } from "@/components/ui/button";
import { isStale } from "../api/use-people";

export function ActionFailure({ error, onReload }: { error: Error; onReload: () => void }) {
  if (!isStale(error)) return <FormAlert>{failureText(error)}</FormAlert>;
  return (
    <FormAlert>
      <p>{staleVersion}</p>
      <Button type="button" variant="outline" className="mt-2 h-11 text-foreground md:h-9" onClick={onReload}>
        Recarregar
      </Button>
    </FormAlert>
  );
}
