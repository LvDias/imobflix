"use client";

import { StatusBadge } from "@/components/shared/status-badge";
import type { Entry } from "../../shared/api/entry-invoice";
import type { Book } from "../../shared/api/use-books";
import { bookLabel } from "../../shared/components/book-picker";
import { EntryAmount, installmentText } from "../../shared/components/entry-amount";
import { Fact, Facts } from "../../shared/components/facts";
import { InvoiceOfEntry } from "../../shared/components/invoice-of-entry";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { entryStatuses } from "../../shared/statuses";
import { shownDate } from "../../shared/periods";

export function EntrySheet({
  book,
  entry,
  trigger,
  headingRef,
}: {
  book: Book;
  entry: Entry;
  trigger: React.ReactElement;
  headingRef: HeadingRef;
}) {
  const { category, subcategory, note } = entry;
  const installment = installmentText(entry);
  return (
    <RecordSheet
      trigger={trigger}
      title={entry.description}
      noticeName="Lançamento"
      description={`Livro: ${bookLabel(book)}`}
      headingRef={headingRef}
    >
      {(close) => (
        <>
          <Facts>
            <Fact label="Valor">
              <EntryAmount entry={entry} />
            </Fact>
            <Fact label="Data da compra">{shownDate(entry.date)}</Fact>
            <Fact label="Categoria">{[category.name, subcategory?.name].filter(Boolean).join(" · ")}</Fact>
            {installment && <Fact label="Parcela">{installment}</Fact>}
            <Fact label="Situação">
              <StatusBadge status={entryStatuses[entry.status]} />
            </Fact>
            {note && <Fact label="Observação">{note}</Fact>}
          </Facts>
          <InvoiceOfEntry bookId={book.id} entry={entry} headingRef={headingRef} onMoved={close} />
        </>
      )}
    </RecordSheet>
  );
}
