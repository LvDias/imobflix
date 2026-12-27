"use client";

import { useState } from "react";
import Link from "next/link";
import { zodResolver } from "@hookform/resolvers/zod";
import { WalletCards } from "lucide-react";
import { useForm } from "react-hook-form";
import { businessDate, formatDay } from "@/components/shared/business-date";
import { EmptyState } from "@/components/shared/empty-state";
import { Fold } from "@/components/shared/fold";
import { formatMoney } from "@/components/shared/money";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import type { Book } from "../../shared/api/use-books";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { NewButton, Rows, RowsSkeleton } from "../../shared/components/rows";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import {
  removeBalance,
  saveBalance,
  useAccountBalances,
  type AccountWithBalance,
  type TypedBalance,
} from "../api/account-balances";
import { accountBalanceSchema, type BalanceInput } from "../schemas/account-balances";
import { MoveForm, MovesList } from "./account-moves";
import { BalanceFields } from "./balance-fields";
import { CheckBalanceForm } from "./check-balance-form";

type Props = { book: Book; headingRef: HeadingRef };

export function AccountBalancesSection({ book, headingRef }: Props) {
  const { href } = useFinanceAddress();
  return (
    <FinanceBlock
      query={useAccountBalances(book.id)}
      errorText="Não foi possível carregar os saldos."
      skeleton={<RowsSkeleton />}
    >
      {(accounts) => (
        <div className="space-y-6">
          {accounts.length === 0 ? (
            <EmptyState
              icon={WalletCards}
              title="Nenhuma conta bancária"
              action={
                <Button asChild className="h-11 md:h-9">
                  <Link href={href("/financeiro/ajustes", { secao: "contas" })}>Ir para contas bancárias</Link>
                </Button>
              }
            />
          ) : (
            <div className="space-y-4">
              <p className="text-sm text-muted-foreground">
                Começa no saldo do banco que você informar e soma o que foi efetivado em cada conta depois. É diferente do
                Saldo acumulado, que é o resultado do livro inteiro.
              </p>
              {accounts.length > 1 && (
                <RecordSheet
                  trigger={<NewButton variant="outline">Movimentar entre contas</NewButton>}
                  title="Movimentar entre contas"
                  description={`Livro: ${bookLabel(book)}`}
                  headingRef={headingRef}
                >
                  {(close) => (
                    <MoveForm
                      book={book}
                      accounts={accounts}
                      headingRef={headingRef}
                      onClose={close}
                    />
                  )}
                </RecordSheet>
              )}
              <Rows>
                {accounts.map((account) => (
                  <AccountRow key={account.account.id} book={book} account={account} headingRef={headingRef} />
                ))}
              </Rows>
            </div>
          )}
          <MovesList key={book.id} bookId={book.id} />
        </div>
      )}
    </FinanceBlock>
  );
}

function changedText(count: number, day: string) {
  const [entries, they] =
    count === 1
      ? ["1 lançamento, fatura ou movimentação", "foi feito ou mudado depois que você informou o saldo. Isso não entra na conta. Se aconteceu"]
      : [`${count} lançamentos, faturas ou movimentações`, "foram feitos ou mudados depois que você informou o saldo. Eles não entram na conta. Se algum aconteceu"];
  return `${entries} até ${day} ${they} depois de você olhar o banco, informe o saldo de novo.`;
}

function AccountRow({ book, account: found, headingRef }: Props & { account: AccountWithBalance }) {
  const { account, current, changed_before, balances } = found;
  const [isOpen, setIsOpen] = useState(false);
  const sheet = { description: `Livro: ${bookLabel(book)}`, headingRef };
  const base = balances[0];
  return (
    <li className="space-y-3 px-4 py-3 text-sm">
      <div>
        <h3 className="font-semibold wrap-anywhere">{account.name}</h3>
        {typeof current === "number" && base ? (
          <>
            <p className="text-lg font-semibold">
              <Money cents={current} /> hoje
            </p>
            <p className="text-muted-foreground">
              Banco em {formatDay(base.date)}: <Money cents={base.amount} />
            </p>
          </>
        ) : (
          <p className="text-muted-foreground">Informe o saldo para começar.</p>
        )}
      </div>
      {base && changed_before > 0 && <p>{changedText(changed_before, formatDay(base.date))}</p>}
      <div className="flex flex-wrap gap-2">
        <RecordSheet
          {...sheet}
          trigger={
            <Button variant="outline" className="h-11 md:h-9" aria-label={`Informar saldo de ${account.name}`}>
              Informar saldo
            </Button>
          }
          title={`Saldo de ${account.name}`}
          noticeName="Saldo da conta"
        >
          {(close) => (
            <BalanceForm
              bookId={book.id}
              accountId={account.id}
              typedDays={balances.map(({ date }) => date)}
              headingRef={headingRef}
              onClose={close}
            />
          )}
        </RecordSheet>
        {base && (
          <RecordSheet
            {...sheet}
            trigger={
              <Button variant="outline" className="h-11 md:h-9" aria-label={`Conferir saldo de ${account.name}`}>
                Conferir saldo
              </Button>
            }
            title={`Conferir ${account.name}`}
            noticeName="Conferir saldo"
          >
            {(close) => <CheckBalanceForm bookId={book.id} account={found} onClose={close} />}
          </RecordSheet>
        )}
      </div>
      {base && (
        <Fold
          title="Saldos informados"
          about={`de ${account.name}`}
          summary={`Último em ${formatDay(base.date)}`}
          isOpen={isOpen}
          onToggle={() => setIsOpen(!isOpen)}
        >
          <ul className="space-y-2">
            {balances.map((balance) => {
              const day = formatDay(balance.date);
              return (
                <li key={balance.date} className="flex flex-wrap items-center justify-between gap-x-3">
                  <span>
                    {day} · <Money cents={balance.amount} />
                  </span>
                  <RecordSheet
                    {...sheet}
                    trigger={
                      <Button
                        variant="outline"
                        className="h-11 md:h-9"
                        aria-label={`Alterar saldo de ${account.name} em ${day}`}
                      >
                        Alterar
                      </Button>
                    }
                    title={`Saldo de ${account.name}`}
                    noticeName="Saldo da conta"
                  >
                    {(close) => (
                      <BalanceForm
                        bookId={book.id}
                        accountId={account.id}
                        balance={balance}
                        headingRef={headingRef}
                        onClose={close}
                      />
                    )}
                  </RecordSheet>
                </li>
              );
            })}
          </ul>
        </Fold>
      )}
    </li>
  );
}

function BalanceForm({
  bookId,
  accountId,
  balance,
  typedDays = [],
  headingRef,
  onClose,
}: {
  bookId: string;
  accountId: string;
  balance?: TypedBalance;
  typedDays?: string[];
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const [opened] = useState(balance);
  const defaultValues: BalanceInput = {
    date: opened?.date ?? businessDate(),
    amount: opened ? formatMoney(Math.abs(opened.amount)) : "",
    sign: opened && opened.amount < 0 ? "negative" : "positive",
  };
  const form = useForm({ resolver: zodResolver(accountBalanceSchema(typedDays)), defaultValues });
  return (
    <RecordForm
      form={form}
      recordId={opened && `${accountId}-${opened.date}`}
      onSave={(typed) => saveBalance(bookId, accountId, typed, opened?.version ?? null)}
      done="Saldo salvo."
      removal={
        opened && {
          label: "Excluir",
          title: `Excluir o saldo de ${formatDay(opened.date)}?`,
          description: "A conta volta ao saldo informado antes deste, se houver um.",
          confirmLabel: "Excluir",
          done: "Saldo excluído.",
          run: () => removeBalance(bookId, accountId, opened),
        }
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      <BalanceFields form={form} fixedDay={opened?.date} />
    </RecordForm>
  );
}
