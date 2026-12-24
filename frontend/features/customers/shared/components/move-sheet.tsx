"use client";

import { useState } from "react";
import { toast } from "sonner";
import { FormSheet, FormSheetFooter, lateText, useLateFailure, useSheetPlace } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import type { Stage } from "../api/use-stages";
import { SaveFailure } from "@/components/shared/save-failure";

export type MoveChoice = { stage: Stage; place: "first" | "last" };

const places = [
  { value: "first", label: "Primeiro da etapa" },
  { value: "last", label: "Último da etapa" },
];

type MoveFormProps = { current: Stage; stages: Stage[]; onMove: (choice: MoveChoice) => Promise<void> };

export function MoveSheet({
  customer,
  current,
  waiting,
  open,
  onOpenChange,
  onClose,
  onCloseAutoFocus,
  ...form
}: Omit<MoveFormProps, "current"> & {
  customer: string;
  current: Stage | undefined;
  waiting?: React.ReactNode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onClose: () => void;
  onCloseAutoFocus: () => void;
}) {
  return (
    <FormSheet
      title={`Mover negócio de ${customer}`}
      open={open}
      startsAtTitle={!current}
      returnsToChoice
      onOpenChange={onOpenChange}
      onCloseAutoFocus={(event) => {
        event.preventDefault();
        // Also when Next hides the page, with the sheet still open.
        if (open) return;
        onCloseAutoFocus();
        onClose();
      }}
    >
      {current ? <MoveForm {...form} current={current} onMoved={() => onOpenChange(false)} /> : waiting}
    </FormSheet>
  );
}

function MoveForm({ current, stages, onMove, onMoved }: MoveFormProps & { onMoved: () => void }) {
  const [stageId, setStageId] = useState(current.id);
  const [place, setPlace] = useState<MoveChoice["place"]>("first");
  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure();
  const placeOf = useSheetPlace();
  const stage = stages.find(({ id }) => id === stageId) ?? current;

  async function submit() {
    setPending(true);
    setFailure(undefined);
    try {
      await onMove({ stage, place });
      if (placeOf() !== "closed") onMoved();
    } catch (error) {
      const place = placeOf();
      if (place === "closed") saidLate(error);
      else if (error instanceof Error) {
        // Still open on the page left behind: whoever comes back finds it there too.
        if (place === "hidden") toast.error(lateText(error));
        setFailure(error);
      }
    }
    setPending(false);
  }

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!pending) void submit();
      }}
    >
      {failure && <SaveFailure error={failure} />}
      <RadioField
        legend="Etapa"
        options={stages.map(({ id, name }) => ({
          value: id,
          label: id === current.id ? `${name} (etapa atual)` : name,
        }))}
        value={stageId}
        onValueChange={setStageId}
        className="gap-0"
      />
      <RadioField
        legend="Posição"
        options={places}
        value={place}
        onValueChange={(value) => setPlace(value === "last" ? "last" : "first")}
        className="gap-0"
      />
      <FormSheetFooter dirty={false} pending={pending} pendingLabel="Movendo…">
        Mover
      </FormSheetFooter>
    </form>
  );
}
