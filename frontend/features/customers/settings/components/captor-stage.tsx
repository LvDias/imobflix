import { Eye } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { FormSheet, FormSheetFooter, useLateFailure, useSheetPlace } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure } from "@/components/shared/save-failure";
import { ItemAction } from "@/features/customers/shared/components/item-options";
import { simpleStages, type SimpleStage } from "@/components/shared/simple-stage";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";

const choices = (["in_contact", "visit", "proposal", "documentation"] as const).map((value) => ({
  value,
  label: simpleStages[value].label,
}));

type Props = {
  stageId: string;
  current: SimpleStage;
  onSave: (stage: SimpleStage) => Promise<unknown>;
  onGone: (error: ApiError) => void;
};

export function ChangeCaptorStage({
  name,
  headingRef,
  ...form
}: Props & { name: string; headingRef: React.RefObject<HTMLElement | null> }) {
  const { sheet, show } = useSheet(headingRef);
  return (
    <>
      <ItemAction
        className="max-md:col-span-2"
        icon={Eye}
        label="Alterar etapa do captador"
        item={`em ${name}`}
        onClick={(event) => show(event.currentTarget)}
      />
      <FormSheet title="Etapa para o captador" description={`Etapa do quadro: ${name}`} returnsToChoice {...sheet}>
        <CaptorStageForm {...form} onClose={() => sheet.onOpenChange(false)} />
      </FormSheet>
    </>
  );
}

function CaptorStageForm({ stageId, current, onSave, onGone, onClose }: Props & { onClose: () => void }) {
  const [opened] = useState(current);
  const [chosen, setChosen] = useState(current);
  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(undefined, { recordId: stageId });
  const placeOf = useSheetPlace();
  const close = () => {
    if (placeOf() !== "closed") onClose();
  };

  async function submit() {
    if (chosen === opened) return close();
    setPending(true);
    setFailure(undefined);
    try {
      await onSave(chosen);
      saidLate.answered();
      toast.success("Etapa para o captador alterada.");
      close();
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) {
        saidLate.answered();
        onGone(error);
        close();
      } else if (!saidLate(error) && error instanceof Error) setFailure(error);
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
        legend="O que o captador vê"
        options={choices}
        value={chosen}
        onValueChange={(value) => setChosen(choices.find((choice) => choice.value === value)?.value ?? chosen)}
        className="gap-0"
      />
      <FormSheetFooter dirty={chosen !== opened} pending={pending} />
    </form>
  );
}
