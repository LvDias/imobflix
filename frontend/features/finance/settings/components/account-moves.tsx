"use client";

import { useRef, useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Controller, useForm } from "react-hook-form";
import { toast } from "sonner";
import { businessDate, formatDay } from "@/components/shared/business-date";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { dropDoubt, leavesWithAccess } from "@/components/shared/lasting-notice";
import { MoneyField } from "@/components/shared/money-field";
import { Money } from "@/components/shared/money-text";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { sayActionFailure } from "../../shared/action-doubt";
import type { Book } from "../../shared/api/use-books";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import { focusHeadingIfLost, type HeadingRef } from "../../shared/components/record-sheet";
import { Rows, RowsSkeleton } from "../../shared/components/rows";
import { SelectField, optionsOf } from "../../shared/components/select-field";
import { useActionId } from "../../shared/components/use-action-id";
import { actionFailure } from "../../shared/invoice-texts";
import {
  movesPerPage,
  registerMove,
  removeMove,
  useAccountMoves,
  type AccountMove,
  type AccountWithBalance,
} from "../api/account-balances";
import { accountMoveSchema } from "../schemas/account-balances";

// The balance of the bank has that day already, so the number of the account stays the same.
function savedText({ sender, receiver, date }: AccountMove, accounts: AccountWithBalance[]) {
  const same = accounts.filter(
    ({ account, balances: [base] }) => [sender.id, receiver.id].includes(account.id) && base && date <= base.date,
  );
  const names = same.map(({ account }) => account.name).join(" e ");
  if (same.length === 0) return "Movimentação salva.";
  return `Movimentação salva. O saldo de ${names} não muda, porque o que você informou já conta este dia.`;
}

export function MoveForm({
  book,
  accounts,
  headingRef,
  onClose,
}: {
  book: Book;
  accounts: AccountWithBalance[];
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const actionId = useActionId();
  const form = useForm({
    resolver: zodResolver(accountMoveSchema),
    defaultValues: { sender: "", receiver: "", date: businessDate(), amount: "" },
  });
  const { errors } = form.formState;
  const options = optionsOf(accounts.map(({ account }) => account));
  return (
    <RecordForm
      form={form}
      onSave={(move) => registerMove(book.id, { ...move, action_id: actionId(move) })}
      done={(saved) => savedText(saved, accounts)}
      headingRef={headingRef}
      onClose={onClose}
    >
      <p className="text-sm text-muted-foreground">Não é receita nem gasto: só muda o dinheiro de lugar.</p>
      <p className="text-sm">
        Se os extratos das duas contas já foram importados com este valor, não registre de novo.
      </p>
      <SelectField form={form} name="sender" label="Sai de" options={options} />
      <SelectField form={form} name="receiver" label="Entra em" options={options} />
      <Controller
        control={form.control}
        name="date"
        render={({ field }) => <DateField {...field} label="Dia" max={businessDate()} error={errors.date?.message} />}
      />
      <FormField label="Valor em reais" error={errors.amount?.message}>
        {(control) => <MoneyField {...control} {...form.register("amount")} />}
      </FormField>
    </RecordForm>
  );
}

export function MovesList({ bookId }: { bookId: string }) {
  const [page, setPage] = useState(1);
  const query = useAccountMoves(bookId, page);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const pages = Math.max(1, Math.ceil((query.data?.meta.total ?? 0) / movesPerPage));
  // The last one of the last page was removed.
  if (query.data && !query.isPlaceholderData && page > pages) setPage(pages);
  return (
    <FinanceBlock query={query} errorText="Não foi possível carregar os saldos." skeleton={<RowsSkeleton />}>
      {({ data, meta }) =>
        meta.total > 0 && (
          <section className="space-y-2">
            <h3 ref={headingRef} tabIndex={-1} className="font-semibold">
              Entre as suas contas
            </h3>
            <Rows>
              {data.map((move) => (
                <MoveRow key={move.id} bookId={bookId} move={move} headingRef={headingRef} />
              ))}
            </Rows>
            {pages > 1 && (
              <Pagination
                page={page}
                totalPages={pages}
                total={meta.total}
                onPageChange={(next) => {
                  setPage(next);
                  headingRef.current?.focus();
                }}
              />
            )}
          </section>
        )
      }
    </FinanceBlock>
  );
}

function MoveRow({ bookId, move, headingRef }: { bookId: string; move: AccountMove; headingRef: HeadingRef }) {
  const client = useQueryClient();
  const reload = () => client.invalidateQueries({ queryKey: ["finance"] });
  const text = `${move.sender.name} para ${move.receiver.name}`;
  const removing = useMutation({
    mutationFn: () => removeMove(bookId, move.id),
    onSuccess: async () => {
      dropDoubt(move.id);
      await reload();
      toast.success("Movimentação excluída.");
      focusHeadingIfLost(headingRef);
    },
    onError: async (error) => {
      const what = "a movimentação foi excluída";
      leavesWithAccess(sayActionFailure(move.id, error, actionFailure(error), what, "confira na lista antes de repetir"));
      await reload();
      focusHeadingIfLost(headingRef);
    },
  });
  return (
    <li className="flex items-center justify-between gap-3 px-4 py-2 text-sm large-text:flex-wrap">
      <div className="min-w-0">
        <p className="font-semibold wrap-anywhere">{text}</p>
        <p className="text-muted-foreground">
          {formatDay(move.date)} · <Money cents={move.amount} />
        </p>
      </div>
      <ConfirmDialog
        trigger={
          <Button
            variant="outline"
            className="h-11 md:h-9"
            aria-disabled={removing.isPending}
            aria-label={removing.isPending ? undefined : `Excluir ${text}, ${formatDay(move.date)}`}
          >
            {removing.isPending ? "Aguarde…" : "Excluir"}
          </Button>
        }
        title="Excluir esta movimentação?"
        description="O saldo de cada conta só muda se o dia dela for depois do último saldo que você informou. Nenhum lançamento é alterado."
        confirmLabel="Excluir"
        onConfirm={() => {
          if (!removing.isPending) removing.mutate();
        }}
        headingRef={headingRef}
      />
    </li>
  );
}
