"use client";

import { useId, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { ErrorState } from "@/components/shared/error-state";
import { FieldProblem } from "@/components/shared/field-problem";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { formatMoney } from "@/components/shared/money";
import { Pagination } from "@/components/shared/pagination";
import { RadioField } from "@/components/shared/radio-field";
import { SearchField } from "@/components/shared/search-field";
import { Button } from "@/components/ui/button";
import { BlockSkeleton } from "../../shared/components/finance-block";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { RowsSkeleton } from "../../shared/components/rows";
import { shownDate } from "../../shared/periods";
import { awaitedQuery } from "../api/imports";
import { commissionOf, dateText, differenceText, otherAmountText, type Commission, type ImportRow } from "../lines";

export type AwaitedList = {
  bookId: string;
  account: { id: string; name: string };
  // Of the other lines: each installment is of one line only.
  settled: ImportRow[];
  headingRef: HeadingRef;
};
type Props = AwaitedList & { row: ImportRow; onChoose: (commission?: Commission) => void };

const label = "É uma comissão, com outro valor";

export function OtherAmount({ row, onChoose, headingRef, ...list }: Props) {
  const triggerRef = useRef<HTMLButtonElement>(null);
  const id = useId();
  const { line, other } = row;
  const of = `${line.description}, ${dateText(line)}`;
  return (
    <div className="space-y-1">
      <p id={id} role="status" className="text-sm wrap-anywhere tabular-nums empty:sr-only">
        {other && otherAmountText(line, other, list.account.name)}
      </p>
      <div className="flex flex-wrap gap-x-4">
        <RecordSheet
          trigger={
            <Button
              ref={triggerRef}
              type="button"
              variant="link"
              aria-label={`${other ? "Trocar a comissão" : label}: ${of}`}
              className="h-auto min-h-11 px-0 text-left whitespace-normal underline md:min-h-9"
            >
              {other ? "Trocar a comissão" : label}
            </Button>
          }
          title="Escolher a comissão"
          description={`${of}. Entrou R$\u00a0${formatMoney(line.amount ?? 0)}.`}
          headingRef={headingRef}
        >
          {(close) => (
            <CommissionForm
              {...list}
              row={row}
              onChoose={(commission) => {
                onChoose(commission);
                close();
              }}
            />
          )}
        </RecordSheet>
        {other && (
          <Button
            type="button"
            variant="link"
            aria-label={`Desfazer a escolha: ${of}`}
            className="h-auto min-h-11 px-0 underline md:min-h-9"
            onClick={() => {
              onChoose();
              triggerRef.current?.focus();
            }}
          >
            Desfazer a escolha
          </Button>
        )}
      </div>
    </div>
  );
}

function CommissionForm({
  bookId,
  account,
  settled,
  row,
  onChoose,
}: Omit<Props, "headingRef" | "onChoose"> & { onChoose: (commission: Commission) => void }) {
  const id = useId();
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const [{ text, page }, setShown] = useState({ text: "", page: 1 });
  const [picked, setPicked] = useState(row.other);
  const [asked, setAsked] = useState(false);
  const query = useQuery(awaitedQuery(bookId, account.id, { text, page }));

  const elsewhere = new Set(settled.filter(({ line }) => line.number !== row.line.number).map((other) => commissionOf(other)?.id));
  const entries = query.data?.data ?? [];
  const free = entries.filter((entry) => !elsewhere.has(entry.id));
  const taken = entries.filter((entry) => elsewhere.has(entry.id));
  const { total, per_page: perPage } = query.data?.meta ?? { total: 0, per_page: 1 };
  const pages = Math.max(1, Math.ceil(total / perPage));

  return (
    <form
      noValidate
      method="post"
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        event.stopPropagation();
        if (picked) return onChoose(picked);
        setAsked(true);
        (listRef.current?.querySelector<HTMLElement>("[role=radio]") ?? searchRef.current)?.focus();
      }}
    >
      <SearchField
        ref={searchRef}
        isPrivate
        label="Buscar pela descrição"
        search={text}
        onSearch={(next) => setShown({ text: next, page: 1 })}
      />
      <div ref={listRef} tabIndex={-1} className="space-y-4 outline-none" aria-busy={query.isFetching}>
        {query.isPending && (
          <BlockSkeleton>
            <RowsSkeleton />
          </BlockSkeleton>
        )}
        {query.isError && (
          <ErrorState
            description="Não foi possível carregar as comissões."
            retrying={query.isFetching}
            onRetry={() => {
              searchRef.current?.focus();
              void query.refetch();
            }}
          />
        )}
        {query.isSuccess && entries.length === 0 && (
          <p role="status" className="text-sm">
            {text ? "Nenhuma comissão aguardando com esta busca." : "Nenhuma comissão aguardando para esta conta bancária."}
          </p>
        )}
        {!query.isError && free.length > 0 && (
          <RadioField
            legend="Comissões aguardando"
            value={picked?.id ?? ""}
            onValueChange={(chosen) => {
              const entry = free.find((one) => one.id === chosen);
              if (entry) setPicked({ id: entry.id, description: entry.description, date: entry.date, amount: entry.amount });
            }}
            options={free.map(({ id: value, description, date, amount }) => ({
              value,
              label: description,
              description: `Prevista para ${shownDate(date)}, R$\u00a0${formatMoney(amount)}`,
            }))}
          />
        )}
        {!query.isError && taken.length > 0 && (
          <p className="text-sm wrap-anywhere text-muted-foreground">
            Já em outra linha deste extrato: {taken.map(({ description }) => description).join("; ")}.
          </p>
        )}
        {!query.isError && pages > 1 && (
          <Pagination
            page={page}
            totalPages={pages}
            total={total}
            onPageChange={(next) => {
              setShown({ text, page: next });
              listRef.current?.focus();
            }}
          />
        )}
      </div>
      <p id={`${id}-difference`} role="status" className="text-sm wrap-anywhere tabular-nums empty:sr-only">
        {picked && `${picked.description}, prevista para ${shownDate(picked.date)}. ${differenceText(picked.amount, row.line.amount ?? 0)}`}
      </p>
      {asked && !picked && <FieldProblem>Escolha uma comissão.</FieldProblem>}
      <FormSheetFooter dirty={picked?.id !== row.other?.id} pending={false} describedBy={`${id}-difference`}>
        Usar esta comissão
      </FormSheetFooter>
    </form>
  );
}
