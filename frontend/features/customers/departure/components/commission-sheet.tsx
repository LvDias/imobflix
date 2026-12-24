"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { FormProvider, useForm } from "react-hook-form";
import { toast } from "sonner";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { SaveFailure } from "@/components/shared/save-failure";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { useMemberDepartureWrites, type SettledDeal } from "../api/use-record";
import { commissionSchema, noCommission, toCommissionBody } from "../schemas/settlement";
import { CommissionFields } from "./commission-fields";

type Props = { departureId: string; deal: SettledDeal; who: string; onDone: () => void };

export function CommissionSheet({ sheet, ...props }: Props & { sheet: SheetControl["sheet"] }) {
  return (
    <FormSheet title={props.deal.commission ? "Alterar comissão" : "Registrar comissão"} startsAtTitle {...sheet}>
      <CommissionForm {...props} />
    </FormSheet>
  );
}

function CommissionForm({ departureId, deal, who, onDone }: Props) {
  const { recordCommission, reload } = useMemberDepartureWrites(departureId);
  const id = useId();
  const isLate = useLateFailure();
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ resolver: zodResolver(commissionSchema), defaultValues: noCommission });
  const { isDirty, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    try {
      await recordCommission(deal.deal_id, { commission: toCommissionBody(values) });
    } catch (error) {
      if (error instanceof ApiError && [404, 409].includes(error.status)) void reload();
      if (!isLate(error) && error instanceof Error) setFailure(error);
      return;
    }
    await reload();
    toast.success("Comissão registrada.");
    // An answer that is late must not close the sheet of another deal, with what is typed in it.
    if (document.getElementById(id)) onDone();
  });

  return (
    <FormProvider {...form}>
      <form id={id} noValidate className="space-y-6" onSubmit={submit}>
        {failure && <SaveFailure error={failure} />}
        <CommissionFields legend="Comissão" />
        <p className="text-sm wrap-anywhere">
          O Imobflix só registra: não faz pagamento. {who} vê e pode aceitar ou não concordar.
        </p>
        <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
          Salvar
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
