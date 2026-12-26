"use client";

import { useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Money } from "@/components/shared/money-text";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import type { Book } from "../../shared/api/use-books";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import {
  removeOpeningBalance,
  saveOpeningBalance,
  useOpeningBalances,
  type OpeningBalance,
} from "../api/opening-balances";
import { openingBalanceSchema } from "../schemas/settings";
import { NewButton, Rows, RowsSkeleton } from "../../shared/components/rows";
import { TextField } from "../../shared/components/text-field";

const signOptions = [
  { value: "positive", label: "Positivo" },
  { value: "negative", label: "Negativo" },
];

function sourceText({ source, year }: OpeningBalance) {
  if (source === "typed") return "Informado por você";
  return source === "carried" ? `Veio do saldo de dezembro de ${year - 1}` : "Sem registros antes deste ano";
}

type Props = { book: Book; headingRef: HeadingRef };

export function OpeningBalancesSection({ book, headingRef }: Props) {
  const sheet = { description: `Livro: ${bookLabel(book)}`, headingRef };
  return (
    <FinanceBlock
      query={useOpeningBalances(book.id)}
      errorText="Não foi possível carregar os ajustes."
      skeleton={<RowsSkeleton />}
    >
      {(balances) => {
        const typedYears = balances.filter(({ source }) => source === "typed").map(({ year }) => year);
        return (
          <div className="space-y-4">
            <RecordSheet
              {...sheet}
              trigger={<NewButton>Informar saldo de outro ano</NewButton>}
              title="Saldo inicial de outro ano"
            >
              {(close) => (
                <OpeningBalanceForm book={book} typedYears={typedYears} headingRef={headingRef} onClose={close} />
              )}
            </RecordSheet>
            {typedYears.length === 0 && <p className="text-sm">Nenhum saldo inicial informado.</p>}
            <Rows>
              {balances.map((balance) => (
                <li key={balance.year} className="flex items-center justify-between gap-3 px-4 py-2 large-text:flex-wrap">
                  <div className="min-w-0 text-sm">
                    <p className="text-base font-semibold md:text-sm">
                      {balance.year} · <Money cents={balance.amount.counted} />
                    </p>
                    {balance.source === "carried" && (
                      <p className="text-muted-foreground">
                        Efetivado: <Money cents={balance.amount.settled} />
                      </p>
                    )}
                    <p className="text-muted-foreground">{sourceText(balance)}</p>
                  </div>
                  <RecordSheet
                    {...sheet}
                    trigger={
                      <Button
                        variant="outline"
                        className="h-11 md:h-9"
                        aria-label={`Alterar saldo inicial de ${balance.year}`}
                      >
                        Alterar
                      </Button>
                    }
                    title={`Saldo inicial de ${balance.year}`}
                  >
                    {(close) => (
                      <OpeningBalanceForm book={book} balance={balance} headingRef={headingRef} onClose={close} />
                    )}
                  </RecordSheet>
                </li>
              ))}
            </Rows>
            <p className="text-sm text-muted-foreground">
              Sem um valor informado, vale o saldo de dezembro do ano anterior.
            </p>
          </div>
        );
      }}
    </FinanceBlock>
  );
}

function OpeningBalanceForm({
  book,
  balance,
  typedYears = [],
  headingRef,
  onClose,
}: Props & { balance?: OpeningBalance; typedYears?: number[]; onClose: () => void }) {
  const [opened] = useState(balance);
  const cents = opened?.amount.counted;
  const version = opened?.version ?? null;
  const defaultValues: { year: string; amount: string; sign: "positive" | "negative" } = {
    year: String(opened?.year ?? ""),
    amount: cents === undefined ? "" : formatMoney(Math.abs(cents)),
    sign: cents !== undefined && cents < 0 ? "negative" : "positive",
  };
  const form = useForm({ resolver: zodResolver(openingBalanceSchema(typedYears)), defaultValues });
  return (
    <RecordForm
      form={form}
      recordId={opened && `${book.id}-${opened.year}`}
      onSave={({ year, amount, sign }) =>
        saveOpeningBalance(book.id, year, sign === "negative" ? -amount : amount, version)
      }
      done="Saldo inicial salvo."
      removal={
        opened && version !== null
          ? {
              label: "Voltar ao calculado",
              title: `Voltar ao saldo calculado de ${opened.year}?`,
              description: "O valor que você informou sai, e vale o saldo de dezembro do ano anterior.",
              confirmLabel: "Voltar ao calculado",
              done: "Agora vale o saldo calculado.",
              run: () => removeOpeningBalance(book.id, opened.year, version),
            }
          : undefined
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      <p className="text-sm text-muted-foreground">
        Quanto havia somando todas as contas bancárias deste livro em 1º de janeiro.
      </p>
      {!opened && <TextField form={form} name="year" label="Ano" numeric />}
      <FormField label="Valor em reais" error={form.formState.errors.amount?.message}>
        {(control) => <MoneyField {...control} {...form.register("amount")} />}
      </FormField>
      <Controller
        control={form.control}
        name="sign"
        render={({ field: { onChange, ...props } }) => (
          <RadioField {...props} legend="O saldo era" options={signOptions} onValueChange={onChange} className="gap-0" />
        )}
      />
    </RecordForm>
  );
}
