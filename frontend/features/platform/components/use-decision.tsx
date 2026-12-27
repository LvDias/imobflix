import { useEffect, useRef, useState } from "react";
import type { FieldValues, UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed, useLateFailure, useSheetPlace } from "@/components/shared/form-sheet";
import { showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { isOfTheArea, useArea, type Answer } from "./area-context";
import { caseChanged, decisionLost, hasStatus, tooMany } from "./check-texts";
import type { SheetProps } from "./decision";

const mustReload = (error: Error) => hasStatus(error, 409) || isUnconfirmed(error);

/** Sends a decision once. After a lost answer, or a case that changed, only reading it again lets another be sent. */
export function useDecision(
  done: string,
  { onSaved, onReload, doubt, onDoubt }: Pick<SheetProps, "onSaved" | "onReload" | "doubt" | "onDoubt">,
) {
  const { ask } = useArea();
  const late = useLateFailure(decisionLost);
  const placeOf = useSheetPlace();
  const [failure, setFailure] = useState<Error>();

  async function send<Values extends FieldValues>(
    form: Pick<UseFormReturn<Values>, "getValues" | "setError">,
    request: () => Promise<Answer<unknown>>,
  ) {
    setFailure(undefined);
    try {
      await ask(request);
    } catch (error) {
      if (!(error instanceof Error) || isOfTheArea(error)) return;
      const isLate = late(error);
      if (mustReload(error)) onDoubt(error);
      else if (!isLate && !showFieldFailure(form, error)) setFailure(error);
      return;
    }
    late.answered();
    toast.success(done);
    onSaved(placeOf() === "shown");
  }

  const shown = doubt ?? failure;
  return {
    send,
    isStopped: Boolean(doubt),
    failure: shown && <DecisionFailure error={shown} onReload={onReload} />,
  };
}

function textOf(error: Error) {
  if (hasStatus(error, 409)) return caseChanged;
  if (hasStatus(error, 429)) return tooMany("Muitas decisões em pouco tempo", error);
  return isUnconfirmed(error) ? decisionLost : failureText(error);
}

function DecisionFailure({ error, onReload }: { error: Error; onReload: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => focusOnMount(ref.current), [error]);
  return (
    <div ref={ref} data-slot="save-failure" tabIndex={-1}>
      <FormAlert>
        <p>{textOf(error)}</p>
        {mustReload(error) && (
          <Button variant="outline" className="mt-2 h-11 text-foreground md:h-9" onClick={onReload}>
            Recarregar
          </Button>
        )}
      </FormAlert>
    </div>
  );
}
