"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { FormProvider, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { maybeDone } from "@/components/shared/failure-text";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import type { Broker } from "@/components/shared/listing-copy/broker-text";
import { brokersText, type DeskDraft } from "@/components/shared/listing-copy/holds";
import { crecisOf, noReader, notAdded } from "@/components/shared/listing-copy/offer-schema";
import { ReadersList } from "@/components/shared/listing-copy/readers-list";
import { useDeskDraft, useDeskWrites } from "@/components/shared/listing-copy/use-desk";
import { RecordBlock } from "@/components/shared/record-block";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";

const schema = z.object({
  readers: z.array(z.custom<Broker>()).min(1, noReader),
  creci: z.string().refine((typed) => !typed.trim(), notAdded),
});
type Values = z.input<typeof schema>;

const unconfirmed = "Não deu para confirmar se o imóvel voltou. Confira na lista antes de repetir.";
export const changedText = "Este imóvel mudou. Confira de novo.";

// After a restore the names may be old, so each offer to chosen ones is confirmed alone, with all of them in sight.
export function ConfirmReaders({
  id,
  titleRef,
  onSaved,
}: {
  id: string;
  titleRef: React.RefObject<HTMLElement | null>;
  onSaved: () => void;
}) {
  const { reloadDraft } = useDeskWrites();
  const query = useDeskDraft(id);
  const [turn, setTurn] = useState(0);
  return (
    <RecordBlock query={query} headingRef={titleRef} what="quem vê este imóvel">
      {(draft) => (
        <ReadersForm
          key={turn}
          draft={draft}
          onSaved={onSaved}
          onReload={async () => {
            await reloadDraft(id);
            setTurn((last) => last + 1);
          }}
        />
      )}
    </RecordBlock>
  );
}

function ReadersForm({
  draft: { absent_readers: absent, property_id: id, readers, version },
  onSaved,
  onReload,
}: {
  draft: DeskDraft;
  onSaved: () => void;
  onReload: () => Promise<unknown>;
}) {
  const { confirmReaders } = useDeskWrites();
  const [failure, setFailure] = useState<Error>();
  const ref = useRef<HTMLFormElement>(null);
  const saidLate = useLateFailure(unconfirmed, { recordId: id });
  const form = useForm<Values>({ resolver: zodResolver(schema), defaultValues: { readers, creci: "" } });
  const { isDirty, isSubmitting } = form.formState;
  const now = useWatch({ control: form.control, name: "readers" });

  async function save(values: Values) {
    setFailure(undefined);
    try {
      await confirmReaders(id, version, crecisOf(values.readers));
    } catch (error) {
      if (saidLate(error)) return;
      if (!showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success("Imóvel confirmado.");
    if (ref.current?.isConnected) onSaved();
  }

  return (
    <FormProvider {...form}>
      <form
        ref={ref}
        noValidate
        className="space-y-6"
        onSubmit={(event) => {
          event.preventDefault();
          if (!isSubmitting) void form.handleSubmit(save)();
        }}
      >
        {failure && (
          <SaveFailure
            error={failure}
            staleText={changedText}
            unconfirmed={maybeDone(failure, "o imóvel voltou", "confira na lista antes de repetir")}
            onReload={onReload}
          />
        )}
        <p className="text-sm">Esta lista é a da cópia de segurança. Quem você tirou depois pode ter voltado.</p>
        {absent > 0 && (
          <p className="text-sm">
            {absent === 1
              ? "1 corretor que você escolheu não participa do catálogo agora e fica fora."
              : `${absent} corretores que você escolheu não participam do catálogo agora e ficam fora.`}
          </p>
        )}
        <ReadersList />
        <FormSheetFooter dirty={isDirty} pending={isSubmitting} pendingLabel="Confirmando…">
          {now.length === 0 ? "Confirmar" : `Confirmar com ${brokersText(now.length)}`}
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
