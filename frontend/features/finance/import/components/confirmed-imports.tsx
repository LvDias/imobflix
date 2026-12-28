"use client";

import { useRef, useState } from "react";
import { formatDateTime } from "@/components/shared/date-time";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { Row, Rows, RowsSkeleton } from "../../shared/components/rows";
import { importsPerPage, useConfirmedImports, type ConfirmedImport } from "../api/confirmed-imports";
import { doneText } from "../lines";
import { UndoImport } from "./undo-import";

export function ConfirmedImports({ bookId }: { bookId: string }) {
  const [page, setPage] = useState(1);
  const query = useConfirmedImports(bookId, page);
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <section aria-labelledby="confirmed-imports" className="mt-10 max-w-xl space-y-4 border-t pt-6">
      <h2 id="confirmed-imports" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        Importações feitas
      </h2>
      <p className="text-sm text-muted-foreground">
        As importações antigas, de antes desta lista, não aparecem aqui e não podem ser desfeitas de uma vez. Para corrigir
        uma delas, mude cada lançamento para Cancelado em Lançamentos.
      </p>
      <FinanceBlock query={query} errorText="Não foi possível carregar as importações." skeleton={<RowsSkeleton />}>
        {({ data, meta }) => {
          const pages = Math.max(1, Math.ceil(meta.total / importsPerPage));
          if (meta.total === 0) return <p className="text-sm">Nenhuma importação para desfazer.</p>;
          return (
            <div className="space-y-4">
              <Rows>
                {data.map((one) => (
                  <ImportRow key={one.id} bookId={bookId} one={one} headingRef={headingRef} />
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
            </div>
          );
        }}
      </FinanceBlock>
    </section>
  );
}

function ImportRow({ bookId, one, headingRef }: { bookId: string; one: ConfirmedImport; headingRef: HeadingRef }) {
  const when = formatDateTime(one.confirmed_at);
  return (
    <Row
      name={<p className="text-sm font-semibold wrap-anywhere">{one.account.name}</p>}
      details={`${when} · ${doneText(one.entries, one.settled_entries, false)}`}
    >
      {one.undone_at ? (
        <p className="text-sm">Desfeita em {formatDateTime(one.undone_at)}</p>
      ) : (
        <RecordSheet
          trigger={
            <Button
              type="button"
              variant="outline"
              className="mt-2 h-11 md:h-9"
              aria-label={`Desfazer importação de ${one.account.name}, ${when}`}
            >
              Desfazer importação
            </Button>
          }
          title="Desfazer importação"
          description={`${one.account.name}, ${when}`}
          headingRef={headingRef}
        >
          {(close) => <UndoImport bookId={bookId} one={one} onClose={close} />}
        </RecordSheet>
      )}
    </Row>
  );
}
