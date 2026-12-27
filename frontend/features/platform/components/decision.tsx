import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useBackToList } from "@/components/shared/back-to-list";
import { Button } from "@/components/ui/button";
import { checksListKey, type CreciCase } from "../api/use-checks";
import { ApprovalSheet } from "./approval-sheet";
import { useArea, type ReasonKind } from "./area-context";
import { queuePath } from "./area-link";
import { ReasonSheet } from "./reason-sheet";

type Kind = "approval" | ReasonKind;
/** What every sheet of a decision receives. */
export type SheetProps = {
  check: CreciCase;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSaved: (isInSight: boolean) => void;
  onReload: () => void;
  /** Why nothing may be sent until the case is read again. It outlives the sheet, which may be closed and opened. */
  doubt?: Error;
  onDoubt: (error: Error) => void;
};

export function Decision({
  title,
  check,
  hasSeenCard,
  onReload,
}: {
  title: string;
  check: CreciCase;
  hasSeenCard: boolean;
  onReload: () => Promise<unknown>;
}) {
  const { draft, setDraft, landing, setLanding } = useArea();
  const queryClient = useQueryClient();
  const { leave } = useBackToList(queuePath);
  const isWaiting = check.state === "waiting";
  const canApprove = isWaiting || check.state === "checked";
  // What was being written when the entry ended comes back in its sheet.
  const [sheet, setSheet] = useState<Kind | undefined>(
    draft?.userId === check.user_id && draft.reopens ? draft.kind : undefined,
  );

  const [doubt, setDoubt] = useState<Error>();

  const propsOf = (kind: Kind): SheetProps => ({
    check,
    open: sheet === kind,
    onOpenChange: (open) => {
      setSheet(open ? kind : undefined);
      if (!open) setDraft(undefined);
    },
    onSaved: (isInSight) => {
      setDraft(undefined);
      void queryClient.invalidateQueries({ queryKey: checksListKey });
      if (!isInSight) return void onReload();
      setSheet(undefined);
      setLanding({ ...landing, isDue: true });
      leave();
    },
    onReload: () => {
      if (draft) setDraft({ ...draft, reopens: false });
      setSheet(undefined);
      void onReload().then(() => setDoubt(undefined));
    },
    doubt,
    onDoubt: setDoubt,
  });

  return (
    <section className="space-y-3">
      <h2 className="text-lg font-semibold">{title}</h2>
      {check.state === "data_changed" && check.can_be_suspended && (
        <p className="text-sm">
          Os dados mudaram depois da conferência. O que depende dela já está fora do ar, e volta se ele desfizer a mudança. Suspenda
          se isso não pode acontecer.
        </p>
      )}
      {!canApprove && !check.can_be_suspended && <p className="text-sm">O corretor precisa pedir de novo.</p>}
      <div className="flex flex-col gap-2 md:flex-row">
        {canApprove && (
          <ApprovalSheet {...propsOf("approval")} hasSeenCard={!isWaiting || hasSeenCard}>
            <Button className="h-11">{isWaiting ? "Aprovar" : "Aprovar de novo"}</Button>
          </ApprovalSheet>
        )}
        {isWaiting && (
          <ReasonSheet {...propsOf("refusal")} kind="refusal">
            <Button variant="outline" className="h-11">
              Recusar
            </Button>
          </ReasonSheet>
        )}
        {check.can_be_suspended && (
          <ReasonSheet {...propsOf("suspension")} kind="suspension">
            <Button variant="destructive" className="h-11">
              Suspender
            </Button>
          </ReasonSheet>
        )}
      </div>
    </section>
  );
}
