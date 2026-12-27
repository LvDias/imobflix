"use client";

import { useId, useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm, useFormState, useWatch } from "react-hook-form";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { useFormSteps } from "@/components/shared/form-steps";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { OptionSelect } from "@/components/shared/option-select";
import { ExternalReference } from "../../shared/components/external-reference";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { removeLoan, saveLoan, type Loan } from "../api/debts";
import { dueDaysFrom, loanSchema } from "../schemas/debts";
import { LastInstallments } from "./last-installments";
import { RateField } from "./rate-field";

const fieldsOfSteps = [
  ["name", "installment", "monthly_rate"],
  ["total_installments", "paid_installments", "next_due_on", "due_day"],
] as const;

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
  const outdatedId = useId();
  const [isOutdated, setOutdated] = useState(false);
  const form = useForm({
    resolver: zodResolver(loanSchema),
    defaultValues: {
      name: opened?.name ?? "",
      installment: opened ? formatMoney(opened.installment) : "",
      total_installments: String(opened?.total_installments ?? ""),
      paid_installments: String(opened?.paid_installments ?? 0),
      next_due_on: opened?.next_due_on ?? "",
      due_day: String(opened?.due_day ?? ""),
      monthly_rate: opened?.monthly_rate?.replace(".", ",") ?? "",
    },
  });
  const steps = useFormSteps(form, fieldsOfSteps);
  const { isDirty } = useFormState({ control: form.control });
  const dueDays = dueDaysFrom(useWatch({ control: form.control, name: "next_due_on" }));
  const main = (
    <>
      <TextField form={form} name="name" label="Nome" />
      <FormField label="Valor da parcela em reais" error={form.formState.errors.installment?.message}>
        {(control) => <MoneyField {...control} {...form.register("installment")} />}
      </FormField>
    </>
  );
  const installments = (
    <>
      <div className="grid grid-cols-2 items-start gap-4 large-text:grid-cols-1">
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
      {dueDays.length > 0 && (
        <Controller
          control={form.control}
          name="due_day"
          render={({ field, fieldState }) => (
            <FormField
              label="Dia do vencimento"
              help="É o dia nos outros meses. Nos mais curtos, vale o último dia."
              error={fieldState.error?.message}
            >
              {(control) => (
                <OptionSelect
                  {...control}
                  {...field}
                  value={dueDays.includes(field.value) ? field.value : ""}
                  options={dueDays.map((day) => ({ value: day, label: `Dia ${day}` }))}
                />
              )}
            </FormField>
          )}
        />
      )}
    </>
  );
  const rate = <RateField form={form} name="monthly_rate" label="Taxa de juros ao mês (%) (opcional)" />;

  return (
    <RecordForm
      form={form}
      recordId={opened?.id}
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
      steps={
        opened
          ? undefined
          : {
              control: steps,
              items: [
                {
                  title: "O empréstimo",
                  content: (
                    <>
                      {main}
                      {rate}
                    </>
                  ),
                },
                { title: "Parcelas e vencimento", content: installments },
              ],
            }
      }
      blockedBy={isOutdated ? outdatedId : undefined}
      headingRef={headingRef}
      onClose={onClose}
    >
      {opened && (
        <>
          {main}
          {installments}
          {rate}
          <LastInstallments
            bookId={bookId}
            loan={opened}
            unsaved={isDirty}
            outdatedId={outdatedId}
            onOutdated={() => setOutdated(true)}
            onClose={onClose}
          />
          <ExternalReference text={opened.external_reference} />
        </>
      )}
    </RecordForm>
  );
}
