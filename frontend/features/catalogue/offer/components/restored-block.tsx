"use client";

import { TriangleAlert } from "lucide-react";
import { useId, useRef, useState } from "react";
import { toast } from "sonner";
import { formatDay, localDateTime } from "@/components/shared/dates";
import { failureText, isStale } from "@/components/shared/failure-text";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { holdWords, type DeskRow } from "@/components/shared/listing-copy/holds";
import { useDeskWrites } from "@/components/shared/listing-copy/use-desk";
import { RecordBlock } from "@/components/shared/record-block";
import { Button } from "@/components/ui/button";
import { useRestored } from "../api/use-offers";
import { changedText } from "./confirm-readers";
import type { Task } from "./offer-row";
import { OfferSummary } from "./offer-summary";
import { action, TakeOut } from "./take-out";

type Props = {
  canWrite: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
  onOpen: (task: Task, row: DeskRow, opener: HTMLElement) => void;
};

const doubt = "catalogue-restored";
const list = "divide-y rounded-lg border px-3";

// Only while some offer waits. It does not close: until each one is confirmed, nobody else sees it.
export function RestoredBlock(props: Props) {
  const query = useRestored();
  // The list below already shows the wait. A failure is told here: nobody would know that the offers are out.
  if (query.isPending) return null;
  return (
    <RecordBlock query={query} headingRef={props.headingRef} what="os imóveis que esperam você confirmar">
      {(rows) => rows.length > 0 && <Waiting {...props} rows={rows} />}
    </RecordBlock>
  );
}

function Waiting({ canWrite, headingRef, onOpen, rows }: Props & { rows: DeskRow[] }) {
  const id = useId();
  const { confirmAll } = useDeskWrites();
  const [isPending, setPending] = useState(false);
  const isSending = useRef(false);
  const { date, time } = localDateTime(rows[0].restored_from ?? undefined);
  const toAll = rows.filter(({ audience }) => audience === "everyone");
  const toChosen = rows.filter(({ audience }) => audience === "chosen");

  async function confirm() {
    if (isSending.current) return;
    isSending.current = true;
    setPending(true);
    try {
      await confirmAll(toAll);
      dropDoubt(doubt);
      toast.success(toAll.length === 1 ? "Imóvel confirmado." : `${toAll.length} imóveis confirmados.`);
      headingRef.current?.focus();
    } catch (error) {
      if (!saidDoubt(error, doubt, "os imóveis voltaram", "confira na lista antes de repetir") && error instanceof Error) {
        toast.error(isStale(error) ? changedText : failureText(error));
      }
    } finally {
      isSending.current = false;
      setPending(false);
    }
  }

  const rowOf = (row: DeskRow, task: Task, label: string) => (
    <WaitingRow key={row.property_id} row={row} canWrite={canWrite} headingRef={headingRef}>
      <Button variant="outline" className={action} onClick={(event) => onOpen(task, row, event.currentTarget)}>
        {label}{" "}
        <span className="sr-only">{row.code}</span>
      </Button>
    </WaitingRow>
  );
  return (
    <section aria-labelledby={id} className="space-y-4 rounded-xl border p-4 text-sm">
      <div className="flex items-start gap-2">
        <TriangleAlert className="mt-1 size-4 shrink-0 text-warning" aria-hidden />
        <h4 id={id} className="text-base font-semibold">
          Confirme os seus imóveis para voltarem ao catálogo
        </h4>
      </div>
      <p>
        O Imobflix precisou voltar a uma cópia de segurança de {formatDay(date)}, às {time}. O que você mudou no catálogo depois disso
        pode ter se perdido, então tiramos os seus imóveis do ar até você conferir. Os endereços liberados foram encerrados: quem
        precisar pede de novo.
      </p>
      <p>Antes de confirmar, veja se cada imóvel ainda deve aparecer e se a autorização de venda continua valendo.</p>
      {!canWrite && <p className="font-semibold">O titular ou um administrador precisa confirmar.</p>}
      {toAll.length > 0 && (
        <div className="space-y-3">
          <h5 className="font-semibold">Para todos os corretores ({toAll.length})</h5>
          {canWrite && <p>Se depois da cópia você deixou algum só para quem escolheu, abra Quem vê e escolha de novo.</p>}
          <ul className={list}>{toAll.map((row) => rowOf(row, "readers", "Quem vê"))}</ul>
          {canWrite && (
            <Button className="h-auto min-h-11 whitespace-normal aria-disabled:opacity-50" aria-disabled={isPending} onClick={() => void confirm()}>
              {isPending ? "Confirmando…" : toAll.length === 1 ? "Confirmar o imóvel" : `Confirmar os ${toAll.length} imóveis`}
            </Button>
          )}
        </div>
      )}
      {toChosen.length > 0 && (
        <div className="space-y-3">
          <h5 className="font-semibold">Só para quem você escolheu ({toChosen.length})</h5>
          <ul className={list}>{toChosen.map((row) => rowOf(row, "restore", "Conferir"))}</ul>
        </div>
      )}
    </section>
  );
}

function WaitingRow({
  row,
  canWrite,
  headingRef,
  children,
}: {
  row: DeskRow;
  canWrite: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
  children: React.ReactNode;
}) {
  const rowRef = useRef<HTMLLIElement>(null);
  // Out for another reason too: confirming it does not bring it back.
  const other = row.holds.find((hold) => hold !== "restored");
  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 py-3">
      <OfferSummary row={row}>{other && <p>{holdWords[other].label}</p>}</OfferSummary>
      {canWrite && (
        <div className="flex flex-wrap gap-2">
          {children}
          <TakeOut row={row} rowRef={rowRef} headingRef={headingRef} />
        </div>
      )}
    </li>
  );
}
