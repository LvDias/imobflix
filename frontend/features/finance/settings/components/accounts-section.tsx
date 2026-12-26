"use client";

import { useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { WalletCards } from "lucide-react";
import { useForm } from "react-hook-form";
import { EmptyState } from "@/components/shared/empty-state";
import type { Book } from "../../shared/api/use-books";
import { useCatalog, type Account } from "../../shared/api/use-catalog";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { ImportLink } from "../../shared/components/import-link";
import { RecordForm } from "../../shared/components/record-form";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { removeAccount, saveAccount } from "../api/records";
import { accountSchema } from "../schemas/settings";
import { removalOf } from "./removal";
import { NewButton, Row, RowButton, Rows, RowsSkeleton } from "../../shared/components/rows";
import { TextField } from "../../shared/components/text-field";

export const lastDigitsHelp = (what: string) =>
  `Só os 4 últimos, para você reconhecer ${what}. Nunca pedimos o número inteiro.`;

type Props = { book: Book; headingRef: HeadingRef };

export function AccountsSection({ book, headingRef }: Props) {
  const sheet = { description: `Livro: ${bookLabel(book)}`, headingRef };
  return (
    <FinanceBlock
      query={useCatalog(book.id)}
      errorText="Não foi possível carregar os ajustes."
      skeleton={<RowsSkeleton />}
    >
      {({ accounts, ids_with_entries }) => (
        <div className="space-y-4">
          <div className="flex flex-wrap gap-2">
            <RecordSheet {...sheet} trigger={<NewButton>Nova conta bancária</NewButton>} title="Nova conta bancária">
              {(close) => <AccountForm book={book} headingRef={headingRef} onClose={close} />}
            </RecordSheet>
            {accounts.length > 0 && <ImportLink className="h-11 max-md:w-full md:h-9" />}
          </div>
          {accounts.length === 0 && (
            <EmptyState
              icon={WalletCards}
              title="Nenhuma conta bancária"
              description="Cadastre a conta do seu banco. Depois, você pode importar o extrato dela, em OFX ou CSV."
            />
          )}
          {accounts.length > 0 && (
            <Rows>
              {accounts.map((account) => (
                <Row
                  key={account.id}
                  details={[account.bank, account.last_digits && `Final ${account.last_digits}`]
                    .filter(Boolean)
                    .join(" · ")}
                  name={
                    <RecordSheet {...sheet} trigger={<RowButton>{account.name}</RowButton>} title={account.name} noticeName="Conta bancária">
                      {(close) => (
                        <AccountForm
                          book={book}
                          account={account}
                          used={ids_with_entries.includes(account.id)}
                          headingRef={headingRef}
                          onClose={close}
                        />
                      )}
                    </RecordSheet>
                  }
                />
              ))}
            </Rows>
          )}
        </div>
      )}
    </FinanceBlock>
  );
}

function AccountForm({
  book,
  account,
  used = false,
  headingRef,
  onClose,
}: Props & { account?: Account; used?: boolean; onClose: () => void }) {
  const [opened] = useState(account);
  const form = useForm({
    resolver: zodResolver(accountSchema),
    defaultValues: {
      name: opened?.name ?? "",
      bank: opened?.bank ?? "",
      last_digits: opened?.last_digits ?? "",
    },
  });
  return (
    <RecordForm
      form={form}
      recordId={opened?.id}
      onSave={({ name, bank, last_digits }) =>
        saveAccount(book.id, opened, { name, bank: bank || null, last_digits: last_digits || null })
      }
      done="Conta bancária salva."
      removal={
        opened &&
        removalOf({
          name: opened.name,
          used,
          feminine: true,
          done: "Conta bancária excluída.",
          run: () => removeAccount(book.id, opened.id),
        })
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      <TextField form={form} name="name" label="Nome da conta bancária" />
      <TextField form={form} name="bank" label="Banco (opcional)" />
      <TextField
        form={form}
        name="last_digits"
        label="Últimos 4 dígitos (opcional)"
        help={lastDigitsHelp("a conta")}
        numeric
      />
    </RecordForm>
  );
}
