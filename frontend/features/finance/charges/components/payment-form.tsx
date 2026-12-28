"use client";

import { useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm, useFormState, useWatch } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { LeaveDialog } from "@/components/shared/leave-dialog";
import { formatMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { useActionId } from "@/components/shared/use-action-id";
import { Button } from "@/components/ui/button";
import { isConflict, RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { payCharge, type Charge } from "../api/charges";
import { shownDate } from "../../shared/periods";
import { paymentSchema } from "../schemas/charge";
import { isWaiting } from "./charge-facts";
import { LastPayments } from "./last-payments";

const paid = ({ late_count, next_due_date }: Charge) => {
  // Ended before the try that got the answer.
  if (!next_due_date) return "Pagamento registrado.";
  return late_count > 0
    ? `Pagamento registrado. Ainda há ${late_count} em atraso.`
    : `Pagamento registrado. Próximo vencimento: ${shownDate(next_due_date)}.`;
};

export function PaymentForm({
  charge,
  onPaidUntil,
  headingRef,
  onClose,
}: {
  charge: Charge;
  onPaidUntil: () => void;
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const [refused, setRefused] = useState(false);
  // Until it fails: another sheet in the place of this one would hide what came of the payment.
  const [sending, setSending] = useState(false);
  const [asking, setAsking] = useState(false);
  const form = useForm({
    resolver: zodResolver(paymentSchema),
    defaultValues: { amount: formatMoney(charge.amount), date: businessDate() },
  });
  const actionIdOf = useActionId();
  const { isDirty } = useFormState({ control: form.control });
  const cents = parseMoney(useWatch({ control: form.control, name: "amount" }));
  const dueDate = charge.next_due_date;
  if (!dueDate) return null;

  const amount = cents ? ` de R$ ${formatMoney(cents)}` : "";
  const expense = charge.card ? `aguardando no ${charge.card.name}` : `${amount} em ${charge.category.name}`.trim();
  const waits = isWaiting(charge);
  return (
    <RecordForm
      form={form}
      onSave={async (values) => {
        setRefused(false);
        setSending(true);
        try {
          return await payCharge(charge, { ...values, due_date: dueDate, action_id: actionIdOf(values) });
        } catch (error) {
          setSending(false);
          setRefused(error instanceof Error && isConflict(error));
          throw error;
        }
      }}
      done={paid}
      saveLabel="Registrar pagamento"
      headingRef={headingRef}
      onClose={onClose}
    >
      <div ref={focusOnMount} tabIndex={-1} className="text-sm">
        <p className="font-semibold">Vencimento de {shownDate(dueDate)}</p>
        {charge.late_count > 1 && <p className="text-muted-foreground">É o mais antigo em aberto.</p>}
      </div>
      <FormField label="Valor pago em reais" error={form.formState.errors.amount?.message}>
        {(control) => <MoneyField {...control} {...form.register("amount")} />}
      </FormField>
      <Controller
        control={form.control}
        name="date"
        render={({ field, fieldState }) => (
          <DateField
            {...field}
            label="Data do pagamento"
            help={charge.card ? undefined : "O dia em que o dinheiro saiu da conta."}
            error={fieldState.error?.message}
          />
        )}
      />
      <div className="space-y-2 text-sm wrap-anywhere text-muted-foreground">
        <p>
          {waits
            ? `O gasto que já está em Aguardando passa ${charge.card ? `para o ${charge.card.name}` : "a Efetivado"}, com este valor e esta data, e a cobrança passa ao próximo vencimento.`
            : `Cria um gasto ${expense} e passa ao próximo vencimento.`}
        </p>
        {!charge.card && (
          <>
            <p>
              Se este pagamento já entrou pela importação do extrato, não registre de novo: edite a cobrança e mude “Pago
              até” para {shownDate(dueDate)}.{waits && " O gasto em Aguardando sai do livro."}
            </p>
            <Button
              type="button"
              variant="outline"
              className="h-11 md:h-9"
              aria-disabled={sending}
              onClick={() => {
                if (sending) return;
                if (isDirty) setAsking(true);
                else onPaidUntil();
              }}
            >
              Mudar “Pago até”
            </Button>
            <LeaveDialog
              open={asking}
              onStay={() => setAsking(false)}
              onLeave={() => {
                setAsking(false);
                onPaidUntil();
              }}
              fallbackFocus={headingRef}
              title="Descartar o que você digitou?"
              description="O que você digitou será perdido."
              leaveLabel="Descartar"
            />
          </>
        )}
      </div>
      {refused && <LastPayments charge={charge} />}
    </RecordForm>
  );
}
