"use client";

import Link from "next/link";
import { useId, useRef, useState } from "react";
import { businessDate } from "@/components/shared/business-date";
import { formatDay } from "@/components/shared/dates";
import { hasPage, holdWords, type DeskRow } from "@/components/shared/listing-copy/holds";
import { SupportContact } from "@/components/shared/support-contact";
import { Button } from "@/components/ui/button";
import { OfferSummary } from "./offer-summary";
import { action, TakeOut } from "./take-out";

export type Task = "check" | "readers" | "partners" | "restore";
type OnOpen = (task: Task, opener: HTMLElement) => void;

export function OfferRow({
  row,
  canWrite,
  headingRef,
  onOpen,
}: {
  row: DeskRow;
  canWrite: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
  onOpen: OnOpen;
}) {
  const id = useId();
  const rowRef = useRef<HTMLLIElement>(null);
  const [isOpen, setOpen] = useState(false);
  const { authorization_ends_on: day, code, is_shown, offer_id } = row;
  const isEnding = is_shown && day && day >= businessDate() && day <= businessDate(7);
  const open = (task: Task, label: string) => (
    <Button variant="outline" className={action} onClick={(event) => onOpen(task, event.currentTarget)}>
      {label}{" "}
      <span className="sr-only">{code}</span>
    </Button>
  );
  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 py-4 text-sm">
      <OfferSummary row={row} />
      <Reasons row={row} canWrite={canWrite} onOpen={onOpen} />
      {isEnding && <p>Sai do catálogo em {formatDay(day)}, quando a autorização vence.</p>}
      {(canWrite || hasPage(row)) && (
        <>
          <Button
            variant="outline"
            className="h-11 md:h-9"
            aria-expanded={isOpen}
            aria-controls={id}
            aria-label={`Mais ações de ${code}`}
            onClick={() => setOpen(!isOpen)}
          >
            Mais ações
          </Button>
          {/* Only hidden: the focus comes back to what opened the sheet. */}
          <div id={id} hidden={!isOpen} className="flex flex-wrap gap-2">
            {hasPage(row) && (
              <Button asChild variant="outline" className={action}>
                <Link href={`/imoveis/catalogo/${offer_id}`}>
                  Ver como os outros veem{" "}
                  <span className="sr-only">{code}</span>
                </Link>
              </Button>
            )}
            {canWrite && (
              <>
                {open("check", "Conferir textos e fotos")}
                {open("readers", "Quem vê")}
                <TakeOut row={row} rowRef={rowRef} headingRef={headingRef} />
              </>
            )}
          </div>
        </>
      )}
    </li>
  );
}

function Reasons({ row, canWrite, onOpen }: { row: DeskRow; canWrite: boolean; onOpen: OnOpen }) {
  const id = useId();
  const [isOpen, setOpen] = useState(false);
  const { code, holds, is_shown } = row;
  const [first, ...others] = is_shown ? [] : holds;
  if (!first) return null;
  return (
    <div className="space-y-2">
      {/* The badge already says the first one. */}
      <Solution hold={first} {...{ row, canWrite, onOpen }} />
      {others.length > 0 && (
        <>
          <Button variant="ghost" className="h-11 px-0 underline md:h-9" aria-expanded={isOpen} aria-controls={id} onClick={() => setOpen(!isOpen)}>
            e mais {others.length}{" "}
            <span className="sr-only">
              {others.length === 1 ? "motivo" : "motivos"} de {code}
            </span>
          </Button>
          <ul id={id} hidden={!isOpen} className="space-y-2">
            {others.map((hold) => (
              <li key={hold} className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <p className="min-w-0 wrap-anywhere">{holdWords[hold].label}</p>
                <Solution hold={hold} {...{ row, canWrite, onOpen }} />
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}

const tasks = {
  check: { task: "check", label: "Conferir" },
  confirm: { task: "partners", label: "Confirmar" },
  restore: { task: "restore", label: "Conferir" },
} as const;

function Solution({
  hold,
  row: { audience, code, property_id },
  canWrite,
  onOpen,
}: {
  hold: DeskRow["holds"][number];
  row: DeskRow;
  canWrite: boolean;
  onOpen: OnOpen;
}) {
  const { way } = holdWords[hold];
  if (way === "support") {
    return (
      <p>
        <SupportContact />
      </p>
    );
  }
  if (typeof way === "object") {
    return (
      <Button asChild variant="outline" className={action}>
        <Link href={`/imoveis/${property_id}${way.hash}`}>
          {way.label}{" "}
          <span className="sr-only">de {code}</span>
        </Link>
      </Button>
    );
  }
  // The ones to everybody are confirmed together, by the button of the block above the list.
  if (!canWrite || (way === "restore" && audience !== "chosen")) return null;
  const { label, task } = tasks[way];
  return (
    <Button variant="outline" className={action} onClick={(event) => onOpen(task, event.currentTarget)}>
      {label}{" "}
      <span className="sr-only">{code}</span>
    </Button>
  );
}
