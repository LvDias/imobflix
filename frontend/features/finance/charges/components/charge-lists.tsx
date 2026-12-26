"use client";

import { ChevronDown } from "lucide-react";
import { useId, useState } from "react";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import type { Charge } from "../api/charges";
import { shownDate } from "../../shared/periods";
import { ChargeBadges, dueText, endedText, frequencies, isDeactivated, lateText } from "./charge-facts";

type Show = (trigger: HTMLElement, next: { mode: "edit" | "pay"; charge: Charge }) => void;
type RowsProps = { title: string; charges: Charge[]; show: Show };

const groups = [
  { title: "Atrasado", has: (charge: Charge) => !isDeactivated(charge) && charge.status === "late", payable: true },
  { title: "Avisar", has: (charge: Charge) => !isDeactivated(charge) && charge.status === "due", payable: true },
  { title: "Em dia", has: (charge: Charge) => !isDeactivated(charge) && charge.status === "up_to_date", payable: true },
  {
    title: "Desativadas",
    has: isDeactivated,
    help: "Não geram avisos, mas continuam somando atraso. Para parar a soma, encerre a cobrança.",
  },
];

export function ChargeLists({ charges, show }: { charges: Charge[]; show: Show }) {
  const wide = useMediaQuery("(min-width: 1280px)");
  const ended = charges.filter(({ status }) => status === "ended");
  return (
    <>
      {groups.map(({ title, has, payable, help }) => {
        const rows = { title, charges: charges.filter(has), show };
        if (rows.charges.length === 0) return null;
        return (
          <Section key={title} title={title} count={rows.charges.length} help={help}>
            {wide ? <ChargeTable {...rows} /> : <ChargeRows {...rows} payable={payable} />}
          </Section>
        );
      })}
      {ended.length > 0 && <EndedCharges charges={ended} show={show} />}
    </>
  );
}

function Section({
  title,
  count,
  help,
  children,
}: {
  title: string;
  count: number;
  help?: string;
  children: React.ReactNode;
}) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="space-y-2">
      <h2 id={id} className="text-base font-semibold">
        {title} <span className="tabular-nums">({count})</span>
      </h2>
      {help && <p className="text-sm text-muted-foreground">{help}</p>}
      {children}
    </section>
  );
}

function ChargeRows({ charges, show, payable }: RowsProps & { payable?: boolean }) {
  return (
    <ul className="divide-y rounded-xl border bg-card">
      {charges.map((charge) => (
        <li key={charge.id} className="space-y-2 px-4 py-3 text-sm">
          <div className="flex items-start justify-between gap-3 large-text:flex-wrap">
            <NameButton charge={charge} show={show} />
            <Money cents={charge.amount} className="flex min-h-11 items-center text-base md:min-h-9 md:text-sm" />
          </div>
          <ChargeBadges charge={charge} />
          <p className="text-muted-foreground tabular-nums">
            {dueText(charge)} · {frequencies[charge.frequency]}
          </p>
          {charge.late_count > 0 && <p className="tabular-nums">{lateText(charge)}</p>}
          {payable && <PayButton charge={charge} show={show} />}
        </li>
      ))}
    </ul>
  );
}

function ChargeTable({ title, charges, show }: RowsProps) {
  return (
    <div className="rounded-xl border bg-card">
      <Table className="table-fixed">
        <TableCaption className="sr-only">Cobranças: {title}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead className="w-[18%] pl-4">Cobrança</TableHead>
            <TableHead>Situação</TableHead>
            <TableHead className="w-[7rem] py-2 whitespace-normal">Próximo vencimento</TableHead>
            <TableHead className="w-[9.75rem] text-right">Em atraso</TableHead>
            <TableHead className="w-[9.75rem] text-right">Valor</TableHead>
            <TableHead className="w-[13rem]">
              <span className="sr-only">Ações</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {charges.map((charge) => (
            <TableRow key={charge.id}>
              <TableCell className="pl-4 whitespace-normal">
                <NameButton charge={charge} show={show} />
              </TableCell>
              <TableCell className="whitespace-normal">
                <ChargeBadges charge={charge} />
              </TableCell>
              <TableCell className="tabular-nums">
                {shownDate(charge.next_due_date ?? "")}
                <span className="block text-muted-foreground">{frequencies[charge.frequency]}</span>
              </TableCell>
              <TableCell className="text-right">
                <Money cents={charge.late_total} />
                {charge.late_count > 0 && (
                  <span className="block text-muted-foreground tabular-nums">
                    {charge.late_count} {charge.late_count === 1 ? "vencimento" : "vencimentos"}
                  </span>
                )}
              </TableCell>
              <TableCell className="text-right">
                <Money cents={charge.amount} />
              </TableCell>
              <TableCell className="pr-4 text-right">
                <PayButton charge={charge} show={show} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

function EndedCharges({ charges, show }: { charges: Charge[]; show: Show }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  return (
    <section aria-labelledby={id} className="space-y-2">
      <h2 id={id} className="text-base font-semibold">
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
          className="flex min-h-11 items-center gap-1 rounded-md focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
        >
          <span className="tabular-nums">Encerradas ({charges.length})</span>
          <ChevronDown className={open ? "size-4 rotate-180" : "size-4"} aria-hidden />
        </button>
      </h2>
      {open && (
        <ul className="divide-y rounded-xl border bg-card">
          {charges.map((charge) => (
            <li key={charge.id} className="px-4 py-2 text-sm">
              <NameButton charge={charge} show={show} />
              <p className="text-muted-foreground tabular-nums">{endedText(charge)}</p>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function NameButton({ charge, show }: { charge: Charge; show: Show }) {
  return (
    <Button
      variant="link"
      className="h-auto min-h-11 max-w-full min-w-0 shrink justify-start px-0 py-1 text-left text-base wrap-anywhere whitespace-normal md:min-h-9 md:text-sm"
      onClick={(event) => show(event.currentTarget, { mode: "edit", charge })}
    >
      {charge.name}
    </Button>
  );
}

export function PayButton({ charge, show }: { charge: Charge; show: Show }) {
  return (
    <Button
      variant="outline"
      className="h-11 max-md:w-full md:h-9"
      aria-label={`Registrar pagamento de ${charge.name}`}
      onClick={(event) => show(event.currentTarget, { mode: "pay", charge })}
    >
      Registrar pagamento
    </Button>
  );
}
