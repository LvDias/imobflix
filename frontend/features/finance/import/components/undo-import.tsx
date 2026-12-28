"use client";

import { useId, useState } from "react";
import { FormAlert } from "@/components/shared/form-alert";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { useCurrentUser } from "@/lib/session";
import { FinanceBlock } from "../../shared/components/finance-block";
import { WriteFailure } from "../../shared/components/record-form";
import { RowsSkeleton } from "../../shared/components/rows";
import { useRecordAction } from "../../shared/components/use-record-action";
import { shownDate } from "../../shared/periods";
import { undoImport, useConfirmedImport, type ConfirmedImport, type ImportedEntry } from "../api/confirmed-imports";
import { formatCount } from "../lines";

const firstShown = 10;
const shownAtOnce = 50;

const reasons: Record<NonNullable<ImportedEntry["blocked_by"]>, string> = {
  removed: "Foi excluído.",
  in_transfer: "Está em uma transferência.",
  changed: "Foi alterado.",
  commission_changed: "A comissão dele mudou: o negócio foi reaberto ou a parte do parceiro mudou.",
};

export function UndoImport({ bookId, one, onClose }: { bookId: string; one: ConfirmedImport; onClose: () => void }) {
  const query = useConfirmedImport(bookId, one.id);
  const { data: user } = useCurrentUser();
  const { element, act, error, unconfirmed, pending, reloading } = useRecordAction(onClose, "Importações feitas");
  return (
    <div ref={element} className="space-y-6 text-sm">
      {error && <WriteFailure error={error} unconfirmed={unconfirmed} reloading={reloading} />}
      <FinanceBlock query={query} errorText="Não foi possível carregar a importação." skeleton={<RowsSkeleton />}>
        {({ items, undone_at }) => {
          const blocked = items.filter(({ blocked_by }) => blocked_by);
          const cancelled = items.filter(({ goes_back_to }) => !goes_back_to);
          const waiting = items.filter(({ goes_back_to }) => goes_back_to);
          const canUndo = !undone_at && blocked.length === 0;
          return (
            <div className="space-y-6">
              {undone_at && <p>Esta importação já foi desfeita.</p>}
              {!undone_at && !canUndo && (
                <>
                  <FormAlert>
                    Esta importação não pode ser desfeita, e nada mudou. Os lançamentos abaixo mudaram depois dela.
                  </FormAlert>
                  <Entries title="Mudaram depois da importação" entries={blocked} detail={({ blocked_by }) => blocked_by && reasons[blocked_by]} />
                  <p>Para corrigir os outros, abra cada um em Lançamentos.</p>
                </>
              )}
              {canUndo && (
                <>
                  <Entries title="Vão para Cancelado" entries={cancelled} />
                  <Entries title="Voltam para Aguardando" entries={waiting} detail={goesBack} />
                  <p>
                    Os cancelados saem dos totais, das metas e dos saldos. Depois, você pode importar o mesmo arquivo de novo.
                  </p>
                  {user?.rental_fees_enabled && (
                    <p>
                      Uma taxa de aluguel que você marcou como “Já está no Financeiro” por causa destes lançamentos continua
                      confirmada: em Taxas de aluguel, toque em Restaurar nela.
                    </p>
                  )}
                </>
              )}
              <div className="grid gap-2 border-t pt-4 sm:grid-cols-2">
                {canUndo && (
                  <Button
                    type="button"
                    variant="destructive"
                    className="h-11 w-full aria-disabled:opacity-50"
                    aria-disabled={pending}
                    onClick={() => {
                      if (pending) return;
                      void act({ name: "Desfazer importação", run: () => undoImport(bookId, one.id), done: "Importação desfeita." });
                    }}
                  >
                    {pending ? "Desfazendo…" : "Desfazer importação"}
                  </Button>
                )}
                <SheetClose asChild>
                  <Button type="button" variant="outline" className="h-11 w-full">
                    Voltar
                  </Button>
                </SheetClose>
              </div>
            </div>
          );
        }}
      </FinanceBlock>
    </div>
  );
}

const goesBack = ({ goes_back_to: before }: ImportedEntry) =>
  before && (
    <>
      Volta para {shownDate(before.date)}, <Money cents={before.amount} />, {before.account ?? "sem conta"}.
    </>
  );

function Entries({
  title,
  entries,
  detail,
}: {
  title: string;
  entries: ImportedEntry[];
  detail?: (entry: ImportedEntry) => React.ReactNode;
}) {
  const id = useId();
  const [shown, setShown] = useState(firstShown);
  const left = entries.length - shown;
  if (entries.length === 0) return null;
  return (
    <section aria-labelledby={id} className="space-y-2">
      <h3 id={id} className="font-semibold">
        {title} ({formatCount(entries.length)})
      </h3>
      <ul className="divide-y">
        {entries.slice(0, shown).map((entry) => (
          <li key={entry.id} className="py-2">
            <p className="wrap-anywhere">{entry.description}</p>
            <p className="text-muted-foreground">
              {shownDate(entry.date)} · <Money cents={entry.amount} sign={entry.brings_money_in ? "+" : "−"} />
            </p>
            {detail && <p>{detail(entry)}</p>}
          </li>
        ))}
      </ul>
      {left > 0 && (
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={() => setShown(shown + shownAtOnce)}>
          Mostrar mais {formatCount(Math.min(left, shownAtOnce))}
        </Button>
      )}
    </section>
  );
}
