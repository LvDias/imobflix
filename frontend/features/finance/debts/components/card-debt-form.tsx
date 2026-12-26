"use client";

import { useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Skeleton } from "@/components/ui/skeleton";
import { useCatalog, type Card } from "../../shared/api/use-catalog";
import { ExternalReference } from "../../shared/components/external-reference";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { removeCardDebt, saveCardDebt, type CardDebt } from "../api/debts";
import { cardDebtSchema } from "../schemas/debts";
import { RateField } from "./rate-field";

type Props = { bookId: string; debt?: CardDebt; headingRef: HeadingRef; onClose: () => void };

export function CardDebtForm(props: Props) {
  return (
    <FinanceBlock
      query={useCatalog(props.bookId)}
      errorText="Não foi possível carregar o formulário."
      skeleton={<Skeleton className="h-80 w-full" />}
    >
      {({ cards }) => <Fields {...props} cards={cards} />}
    </FinanceBlock>
  );
}

function Fields({ bookId, debt, headingRef, onClose, cards }: Props & { cards: Card[] }) {
  const [opened] = useState(debt);
  const actionId = useActionId();
  const form = useForm({
    resolver: zodResolver(cardDebtSchema),
    defaultValues: {
      name: opened?.name ?? "",
      card: opened?.card?.id ?? "",
      balance: opened ? formatMoney(opened.balance) : "",
      monthly_rate: opened?.monthly_rate.replace(".", ",") ?? "",
      monthly_payment: opened ? formatMoney(opened.monthly_payment) : "",
    },
  });
  const { errors } = form.formState;
  const options = optionsOf(cards);
  const own = opened?.card;
  if (own && !cards.some(({ id }) => id === own.id)) {
    options.push({ value: own.id, label: `${own.name} (excluído dos ajustes)` });
  }
  return (
    <RecordForm
      form={form}
      recordId={opened?.id}
      onSave={(fields) => saveCardDebt(bookId, opened, fields, actionId(fields))}
      done="Dívida salva."
      removal={
        opened && {
          label: "Excluir dívida",
          title: "Excluir a dívida?",
          description: "Ela sai do total e do patrimônio. Os lançamentos não mudam.",
          confirmLabel: "Excluir dívida",
          done: "Dívida excluída.",
          run: () => removeCardDebt(bookId, opened),
        }
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      <TextField form={form} name="name" label="Nome da dívida" />
      {options.length > 0 && (
        <SelectField form={form} name="card" label="Cartão (opcional)" emptyLabel="Nenhum" options={options} />
      )}
      <FormField
        label="Saldo devedor em reais"
        help={`Atualize quando receber a fatura. O sistema não calcula os juros do mês sozinho.${opened ? " Quitou? Exclua a dívida." : ""}`}
        error={errors.balance?.message}
      >
        {(control) => <MoneyField {...control} {...form.register("balance")} />}
      </FormField>
      <RateField form={form} name="monthly_rate" label="Taxa de juros ao mês (%)" />
      <FormField label="Pagamento por mês em reais" error={errors.monthly_payment?.message}>
        {(control) => <MoneyField {...control} {...form.register("monthly_payment")} />}
      </FormField>
      <ExternalReference text={opened?.external_reference} />
    </RecordForm>
  );
}
