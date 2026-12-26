"use client";

import { useRef } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { shownDate } from "../../shared/periods";
import { unpairTransfer, type Counterpart, type Reconciled } from "../api/reconciliation";
import { unpairedText } from "../texts";
import { EntrySide } from "./entry-side";
import { useRowAction } from "./use-row-action";

export function PairedRow({
  item: { entry, counterpart },
  personalId,
  headingRef,
  onLeft,
}: {
  item: Reconciled;
  personalId: string;
  headingRef: HeadingRef;
  onLeft: () => void;
}) {
  const { run, running } = useRowAction();
  const asked = useRef<Counterpart>(null);
  const undo = () => {
    if (!asked.current) return;
    const { transfer_id: id, transfer_version } = asked.current;
    void run(
      { name: id, key: `unpair-${id}`, what: unpairedText(entry) },
      async () => {
        await unpairTransfer(id, transfer_version);
        toast.success("Par desfeito.");
      },
      onLeft,
    );
  };
  return (
    <>
      <EntrySide label="Empresa" entry={entry} isRow />
      <div className="space-y-3 border-t pt-4 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-6">
        {counterpart ? (
          <>
            <EntrySide
              label={counterpart.book.name}
              labelAlways={counterpart.book.id !== personalId}
              entry={counterpart.entry}
            />
            <ConfirmDialog
              trigger={
                <Button
                  variant="outline"
                  className="h-11 aria-disabled:opacity-50 max-md:w-full md:h-9"
                  aria-label={`Desfazer par de ${entry.description}, ${shownDate(entry.date)}`}
                  aria-disabled={running !== undefined}
                  onClick={(event) => {
                    if (running) event.preventDefault();
                    else asked.current = counterpart;
                  }}
                >
                  {running ? "Desfazendo…" : "Desfazer par"}
                </Button>
              }
              title="Desfazer o par?"
              description="Os dois lançamentos continuam, cada um no seu livro."
              confirmLabel="Desfazer par"
              onConfirm={undo}
              headingRef={headingRef}
            />
          </>
        ) : (
          <p className="text-sm">Só quem tem acesso aos dois livros pode ver o outro lado e desfazer o par.</p>
        )}
      </div>
    </>
  );
}
