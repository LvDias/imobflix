"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { FormProvider, useForm } from "react-hook-form";
import { toast } from "sonner";
import { maybeDone } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Textarea } from "@/components/ui/textarea";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { useMyDepartureWrites, type SettledDeal } from "../api/use-record";
import { contestSchema, noCommission, toCommissionBody } from "../schemas/settlement";
import { CommissionFields } from "./commission-fields";

const sent = "a contestação foi enviada";
const next = "confira o negócio antes de repetir";

type Props = { departureId: string; deal: SettledDeal; onDone: () => void };

export function ContestSheet({ sheet, ...props }: Props & { sheet: SheetControl["sheet"] }) {
  return (
    <FormSheet title={props.deal.contestable ? "Contestar e pedir comissão" : "Contestar a retenção"} startsAtTitle {...sheet}>
      <ContestForm {...props} />
    </FormSheet>
  );
}

function ContestForm({ departureId, deal, onDone }: Props) {
  const asksCommission = Boolean(deal.contestable);
  const { contest, reload } = useMyDepartureWrites(departureId);
  const id = useId();
  const isLate = useLateFailure(`Não deu para confirmar se ${sent}. Confira o negócio antes de repetir.`);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({
    resolver: zodResolver(contestSchema(asksCommission)),
    defaultValues: { reason: "", ...noCommission },
  });
  const { errors, isDirty, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async ({ reason, ...commission }) => {
    setFailure(undefined);
    try {
      await contest(deal.deal_id, { reason, ...(asksCommission && { commission: toCommissionBody(commission) }) });
    } catch (error) {
      // What was written stays here to be copied; the page behind already shows what changed.
      if (!(error instanceof Error)) return;
      if (isUnconfirmed(error) || (error instanceof ApiError && [404, 409].includes(error.status))) void reload();
      if (isLate(error) || showFieldFailure(form, error)) return;
      setFailure(error);
      return;
    }
    await reload();
    toast.success("Contestação enviada.");
    // An answer that is late must not close the sheet of another deal, with what is typed in it.
    if (document.getElementById(id)) onDone();
  });

  return (
    <FormProvider {...form}>
      <form id={id} noValidate className="space-y-6" onSubmit={submit}>
        {failure && <SaveFailure error={failure} unconfirmed={maybeDone(failure, sent, next)} />}
        {!asksCommission && (
          <p className="text-sm">O prazo continua correndo enquanto a imobiliária não responde.</p>
        )}
        <FormField
          label="Motivo"
          help="O titular e os administradores leem o motivo. Não escreva CPF, telefone ou renda do cliente."
          error={errors.reason?.message}
        >
          {(field) => <Textarea {...field} {...form.register("reason")} />}
        </FormField>
        {asksCommission && <CommissionFields legend="Comissão pedida" />}
        <FormSheetFooter dirty={isDirty} pending={isSubmitting} pendingLabel="Enviando…">
          Enviar contestação
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
