"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import type { Entry } from "../../shared/api/entry-invoice";
import type { Book } from "../../shared/api/use-books";
import { EntryAmount } from "../../shared/components/entry-amount";
import { Fact, Facts } from "../../shared/components/facts";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { settleEntry } from "../api/entries";
import { settlementSchema } from "../schemas/entry";
import { EntryDateField } from "./common-fields";

export function SettleForm({
  book,
  entry,
  headingRef,
  onClose,
}: {
  book: Book;
  entry: Entry;
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const today = businessDate();
  const form = useForm({
    resolver: zodResolver(settlementSchema),
    defaultValues: { date: entry.date > today ? today : entry.date },
  });
  return (
    <RecordForm
      form={form}
      recordId={entry.id}
      onSave={({ date }) => settleEntry(book.id, entry, date)}
      done="Lançamento efetivado."
      saveLabel="Marcar como efetivado"
      headingRef={headingRef}
      onClose={onClose}
    >
      <Facts>
        <Fact label="Descrição">{entry.description}</Fact>
        <Fact label="Valor">
          <EntryAmount entry={entry} />
        </Fact>
      </Facts>
      <EntryDateField
        control={form.control}
        help="Se o dinheiro caiu em outro dia, corrija a data. O mês do lançamento muda junto."
      />
    </RecordForm>
  );
}
