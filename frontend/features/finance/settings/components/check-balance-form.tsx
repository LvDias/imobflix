"use client";

import { useRef } from "react";
import Link from "next/link";
import { zodResolver } from "@hookform/resolvers/zod";
import { useMutation } from "@tanstack/react-query";
import { useForm } from "react-hook-form";
import { businessDate, formatDay } from "@/components/shared/business-date";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { formatMoney } from "@/components/shared/money";
import { Money } from "@/components/shared/money-text";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { EntryAmount } from "../../shared/components/entry-amount";
import { WriteFailure } from "../../shared/components/record-form";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { useRecordAction } from "../../shared/components/use-record-action";
import { checkBalance, saveBalance, type AccountWithBalance, type BalanceCheck } from "../api/account-balances";
import { accountBalanceSchema, type BalanceOutput } from "../schemas/account-balances";
import { BalanceFields } from "./balance-fields";

type Explaining = BalanceCheck["entries"][number];

const reasonText: Record<Explaining["reason"], string> = {
  without_account: "Efetivado sem conta bancária",
  pending: "Ainda aguardando",
  same_amount: "Pode estar repetido, ou não ter saído no banco",
  changed_before: "Feito ou mudado depois do saldo informado",
};

function resultText(difference: number) {
  if (difference === 0) return "Bate com o banco.";
  return `O banco tem R$ ${formatMoney(Math.abs(difference))} a ${difference > 0 ? "mais" : "menos"} que o Imobflix.`;
}

export function CheckBalanceForm({
  bookId,
  account: { account, balances },
  onClose,
}: {
  bookId: string;
  account: AccountWithBalance;
  onClose: () => void;
}) {
  const form = useForm({
    resolver: zodResolver(accountBalanceSchema([])),
    defaultValues: { date: businessDate(), amount: "", sign: "positive" as const },
  });
  const sending = useRef(false);
  const checking = useMutation({
    mutationFn: (stated: BalanceOutput) => checkBalance(bookId, account.id, stated),
    onSettled: () => {
      sending.current = false;
    },
  });
  const {
    element,
    act,
    error: savingError,
    unconfirmed,
    pending: isUsing,
    reloading,
  } = useRecordAction(onClose, "Saldos informados");
  const { data: result, error } = checking;
  const newest = balances[0];

  const check = (stated: BalanceOutput) => {
    if (sending.current || isUsing) return;
    sending.current = true;
    checking.mutate(stated, {
      onError: (failure) => {
        if (showFieldFailure(form, failure)) checking.reset();
      },
    });
  };
  const adoptBank = ({ date, stated }: BalanceCheck) => {
    const version = balances.find((balance) => balance.date === date)?.version ?? null;
    void act({
      name: "Usar o saldo do banco",
      run: () => saveBalance(bookId, account.id, { date, amount: stated }, version),
      done: "Saldo salvo.",
    });
  };

  return (
    <form noValidate method="post" onSubmit={(event) => void form.handleSubmit(check)(event)} className="space-y-6">
      {error && <SaveFailure key={checking.submittedAt} error={error} unconfirmed={false} />}
      <BalanceFields form={form} />
      {result && (
        <div className="space-y-4 border-t pt-6 text-sm">
          <p key={checking.submittedAt} ref={focusOnMount} tabIndex={-1} className="text-base font-semibold">
            {resultText(result.difference)}
          </p>
          <Comparison result={result} />
          {result.difference !== 0 && (
            <>
              <Explanations bookId={bookId} result={result} />
              <p>
                Pode faltar um lançamento, ou uma movimentação entre as suas contas. O Imobflix não cria nada por conta
                própria.
              </p>
              <div ref={element} className="space-y-2 border-t pt-4">
                {savingError && (
                  <WriteFailure error={savingError} unconfirmed={unconfirmed} reloading={reloading} />
                )}
                <Button
                  type="button"
                  variant="outline"
                  className="h-11 w-full"
                  aria-disabled={isUsing || checking.isPending}
                  aria-describedby="usar-saldo-do-banco"
                  onClick={() => {
                    if (!isUsing && !checking.isPending) adoptBank(result);
                  }}
                >
                  {isUsing ? "Aguarde…" : "Usar o saldo do banco"}
                </Button>
                <p id="usar-saldo-do-banco" className="text-muted-foreground">
                  {newest && newest.date > result.date
                    ? `O saldo de hoje não muda: ele começa no que você informou em ${formatDay(newest.date)}.`
                    : "O novo saldo passa a valer a partir deste dia."}{" "}
                  A diferença continua sem explicação.
                </p>
              </div>
            </>
          )}
        </div>
      )}
      <FormSheetFooter dirty={false} pending={checking.isPending || isUsing} pendingLabel="Conferindo…" cancelLabel="Fechar">
        Conferir
      </FormSheetFooter>
    </form>
  );
}

function Comparison({ result }: { result: BalanceCheck }) {
  const moved = [
    { label: "Entrou", cents: result.entries_in },
    { label: "Saiu", cents: -result.entries_out },
    { label: "Faturas pagas", cents: -result.invoices },
    { label: "Recebido de outra conta sua", cents: result.moves_in },
    { label: "Enviado para outra conta sua", cents: -result.moves_out },
  ];
  const lines = [
    { label: `Saldo em ${formatDay(result.base.date)}`, cents: result.base.amount },
    ...moved.filter(({ cents }) => cents !== 0),
    { label: "Pelo Imobflix", cents: result.expected },
    { label: "Pelo banco", cents: result.stated },
  ];
  return (
    <dl className="space-y-1">
      {lines.map(({ label, cents }) => (
        <div key={label} className="flex flex-wrap justify-between gap-x-4">
          <dt>{label}</dt>
          <dd>
            <Money cents={cents} />
          </dd>
        </div>
      ))}
    </dl>
  );
}

function Explanations({ bookId, result: { entries, entries_total } }: { bookId: string; result: BalanceCheck }) {
  const { entryAt } = useFinanceAddress();
  if (entries.length === 0) return <p>Nenhum lançamento explica sozinho.</p>;
  return (
    <section className="space-y-2">
      <h3 className="font-semibold">O que pode explicar</h3>
      <ul className="divide-y">
        {entries.map(({ entry, reason, matches_difference, is_removed }) => (
          <li key={entry.id} className="py-2">
            <div className="flex flex-wrap items-center justify-between gap-x-4">
              {is_removed ? (
                <span className="wrap-anywhere">{entry.description}</span>
              ) : (
                <Link
                  href={entryAt(bookId, entry.date, entry.id)}
                  className="inline-flex min-h-11 items-center wrap-anywhere text-primary underline underline-offset-4"
                >
                  {entry.description}
                </Link>
              )}
              <EntryAmount entry={entry} />
            </div>
            {matches_difference && <p className="font-semibold">Mesmo valor da diferença</p>}
            <p className="text-muted-foreground">
              {formatDay(entry.date)} · {is_removed ? "Excluído depois do saldo informado" : reasonText[reason]}
            </p>
          </li>
        ))}
      </ul>
      {entries_total > entries.length && (
        <p className="text-muted-foreground">
          Mostrando {entries.length} de {entries_total} lançamentos.
        </p>
      )}
    </section>
  );
}
