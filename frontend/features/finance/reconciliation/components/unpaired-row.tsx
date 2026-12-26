"use client";

import { useId, useRef, useState } from "react";
import { toast } from "sonner";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { Button } from "@/components/ui/button";
import type { Entry } from "../../shared/api/entry-invoice";
import type { Book } from "../../shared/api/use-books";
import { shownDate } from "../../shared/periods";
import { pairEntries, unpairTransfer, type Reconciled } from "../api/reconciliation";
import { dayDifference, unpairedText } from "../texts";
import { EntrySide } from "./entry-side";
import { focusRow } from "./row-focus";
import { useRowAction } from "./use-row-action";

const mostSuggestions = 20;
// They come with the nearest date first.
const firstSuggestions = 3;

export function UnpairedRow({
  item: { entry, suggestions },
  company,
  personal,
  onLeft,
  onCreate,
}: {
  item: Reconciled;
  company: Book;
  personal: Book;
  onLeft: () => void;
  onCreate: (trigger: HTMLElement) => void;
}) {
  const captionId = useId();
  const listRef = useRef<HTMLUListElement>(null);
  const [showsAll, setShowsAll] = useState(false);
  const afterRedraw = useAfterRedraw();
  const shown = showsAll ? suggestions : suggestions.slice(0, firstSuggestions);
  const others = suggestions.length - shown.length;
  const pairing = useRowAction();
  const undoing = useRowAction();
  const busy = pairing.running !== undefined;

  const undo = (id: string, version: string) =>
    undoing.run(
      { name: id, key: `unpair-${id}`, what: unpairedText(entry) },
      async () => {
        await unpairTransfer(id, version);
        toast.success("Par desfeito.");
      },
      () => focusRow(entry.id),
    );

  const pair = (other: Entry) =>
    pairing.run(
      { name: other.id, key: `pair-${entry.id}`, what: `o lançamento de ${shownDate(entry.date)} foi pareado` },
      async () => {
        const { id, version } = await pairEntries(company.id, entry, personal.id, other);
        toast.success("Lançamentos pareados.", {
          action: { label: "Desfazer", onClick: () => void undo(id, version) },
        });
      },
      onLeft,
    );

  return (
    <>
      <EntrySide label="Empresa" entry={entry} isRow />
      <div className="space-y-3 border-t pt-4 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-6">
        {suggestions.length === 0 && <p className="text-sm">Nenhum lançamento parecido no livro pessoal.</p>}
        {suggestions.length > 0 && (
          <div>
            <p id={captionId} className="text-sm text-muted-foreground">
              Mesmo valor, até 5 dias de diferença
            </p>
            <ul ref={listRef} aria-labelledby={captionId} className="divide-y">
              {shown.map((other) => (
                <li key={other.id} className="flex flex-col gap-2 py-3 md:flex-row md:items-center md:justify-between md:gap-4">
                  <div className="min-w-0 text-sm wrap-anywhere">
                    <p className="font-semibold">{other.description}</p>
                    <p className="text-muted-foreground tabular-nums">
                      {[shownDate(other.date), other.category.name, dayDifference(entry.date, other.date)].join(" · ")}
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    className="h-11 aria-disabled:opacity-50 max-md:w-full md:h-9"
                    aria-label={`${pairing.running === other.id ? "Pareando…" : "Parear"} com ${other.description}, ${shownDate(other.date)}`}
                    aria-disabled={busy}
                    onClick={() => void pair(other)}
                  >
                    {pairing.running === other.id ? "Pareando…" : "Parear"}
                  </Button>
                </li>
              ))}
            </ul>
            {others > 0 && (
              <Button
                variant="link"
                className="h-11 px-0 underline md:h-9"
                aria-label={`Ver mais ${others} ${others === 1 ? "parecido" : "parecidos"} com ${entry.description}, ${shownDate(entry.date)}`}
                onClick={() => {
                  setShowsAll(true);
                  // This button goes away.
                  afterRedraw(() => listRef.current?.querySelectorAll("button")[firstSuggestions]?.focus());
                }}
              >
                Ver mais {others}
              </Button>
            )}
            <div className="space-y-1 text-sm text-muted-foreground">
              {showsAll && suggestions.length === mostSuggestions && (
                <p>Aqui aparecem só os {mostSuggestions} de data mais próxima.</p>
              )}
              {shown.some(({ date }) => date !== entry.date) && (
                <p>As datas são mantidas até alguém editar a transferência.</p>
              )}
            </div>
          </div>
        )}
        <Button
          variant="outline"
          className="h-11 aria-disabled:opacity-50 max-md:w-full md:h-9"
          aria-label={`Criar o lado que falta de ${entry.description}, ${shownDate(entry.date)}`}
          aria-disabled={busy}
          onClick={(event) => !busy && onCreate(event.currentTarget)}
        >
          Criar o lado que falta
        </Button>
      </div>
    </>
  );
}
