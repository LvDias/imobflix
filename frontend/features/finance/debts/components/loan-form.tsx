"use client";

import { useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm, useFormState } from "react-hook-form";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { ExternalReference } from "../../shared/components/external-reference";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { removeLoan, saveLoan, type Loan } from "../api/debts";
import { loanSchema } from "../schemas/debts";
import { LastInstallments } from "./last-installments";
import { RateField } from "./rate-field";

export function LoanForm({
  bookId,
  loan,
  headingRef,
  onClose,
}: {
  bookId: string;
  loan?: Loan;
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const [opened] = useState(loan);
  const actionId = useActionId();
  const form = useForm({
    resolver: zodResolver(loanSchema),
    defaultValues: {
      name: opened?.name ?? "",
      installment: opened ? formatMoney(opened.installment) : "",
      total_installments: String(opened?.total_installments ?? ""),
      paid_installments: String(opened?.paid_installments ?? 0),
      next_due_on: opened?.next_due_on ?? "",
      monthly_rate: opened?.monthly_rate?.replace(".", ",") ?? "",
    },
  });
  const { isDirty } = useFormState({ control: form.control });
  return (
    <RecordForm
      form={form}
      onSave={(fields) => saveLoan(bookId, opened, fields, actionId(fields))}
      done="Empréstimo salvo."
      removal={
        opened && {
          label: "Excluir empréstimo",
          title: "Excluir o empréstimo?",
          description:
            "Ele sai do total e do patrimônio. Se houver parcelas registradas aqui, é preciso desfazer cada uma antes, e os gastos delas também são excluídos.",
          confirmLabel: "Excluir empréstimo",
          done: "Empréstimo excluído.",
          run: () => removeLoan(bookId, opened),
        }
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      <TextField form={form} name="name" label="Nome" />
      <FormField label="Valor da parcela em reais" error={form.formState.errors.installment?.message}>
        {(control) => <MoneyField {...control} {...form.register("installment")} />}
      </FormField>
      <div className="grid grid-cols-2 items-start gap-4">
        <TextField form={form} name="total_installments" label="Total de parcelas" numeric />
        <TextField form={form} name="paid_installments" label="Parcelas já pagas" numeric />
      </div>
      <Controller
        control={form.control}
        name="next_due_on"
        render={({ field, fieldState }) => (
          <DateField {...field} label="Vencimento da próxima parcela" error={fieldState.error?.message} />
        )}
      />
      <RateField form={form} name="monthly_rate" label="Taxa de juros ao mês (%) (opcional)" />
      {opened && isDirty && (
        <p className="border-t pt-6 text-sm text-muted-foreground">
          Salve ou cancele as mudanças para desfazer uma parcela registrada.
        </p>
      )}
      {opened && !isDirty && <LastInstallments bookId={bookId} loan={opened} onClose={onClose} />}
      <ExternalReference text={opened?.external_reference} />
    </RecordForm>
  );
}
