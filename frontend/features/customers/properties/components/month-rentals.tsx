"use client";

import Link from "next/link";
import { useRef } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { businessDate } from "@/components/shared/business-date";
import type { MonthRental, MonthSums, RentalFilter } from "../schemas/month";
import { MonthLines } from "./month-details";
import { monthPath, monthText, monthTitle, moveMonth, reais } from "./month-texts";

// By the month in which the rents are due. `last` is the last one that the API answers.
export function DueMonthPicker({
  month,
  last,
  count,
  onChange,
}: {
  month: string;
  last: string;
  // Of the month on the screen, said when it changes. Undefined while it loads.
  count: number | undefined;
  onChange: (month: string) => void;
}) {
  const previousRef = useRef<HTMLButtonElement>(null);
  const current = businessDate().slice(0, 7);
  const isLast = month >= last;
  return (
    <div className="space-y-2">
      <div role="group" aria-label="Mês do vencimento" className="flex flex-wrap items-center gap-2">
        <Button
          ref={previousRef}
          variant="outline"
          size="icon"
          className="size-11 md:size-9"
          aria-label="Mês anterior"
          onClick={() => onChange(moveMonth(month, -1))}
        >
          <ChevronLeft aria-hidden />
        </Button>
        <p className="min-w-0 flex-1 text-center text-sm font-semibold sm:flex-none">Vencem em {monthText(month)}</p>
        {/* Not `disabled`: the focus stays on it when the last month arrives. */}
        <Button
          variant="outline"
          size="icon"
          className="size-11 aria-disabled:opacity-50 md:size-9"
          aria-label="Próximo mês"
          aria-disabled={isLast}
          onClick={() => {
            if (!isLast) onChange(moveMonth(month, 1));
          }}
        >
          <ChevronRight aria-hidden />
        </Button>
        {month !== current && (
          <Button
            variant="link"
            className="h-11 px-0 md:h-9"
            onClick={() => {
              // It leaves with the click.
              previousRef.current?.focus();
              onChange(current);
            }}
          >
            Voltar para este mês
          </Button>
        )}
      </div>
      <p role="status" className="sr-only">
        {count !== undefined && `${monthTitle(month)}, ${count} ${count === 1 ? "aluguel" : "aluguéis"}`}
      </p>
    </div>
  );
}

export function MonthSumsList({ sums }: { sums: MonthSums }) {
  const rows: [string, number | null, string][] = [
    ["A receber", sums.toReceive, "Neste mês. Do que o inquilino paga direto ao proprietário, só a sua taxa."],
    ["Em atraso", sums.late, "De todos os meses."],
    [
      "De proprietários com você",
      sums.ofOwners,
      "Recebido e ainda não repassado, de todos os meses. Confira com o seu extrato.",
    ],
    ["Adiantado por você", sums.advanced || null, "Já repassado antes de receber."],
    ["Pago a mais por inquilinos", sums.paidInExcess || null, "Precisa ser devolvido ou combinado."],
  ];
  return (
    <dl className="grid gap-4 text-sm sm:grid-cols-2 lg:grid-cols-3">
      {rows.map(
        ([name, cents, help]) =>
          cents !== null && (
            <div key={name} className="space-y-1">
              <dt className="font-semibold">{name}</dt>
              <dd className="text-lg font-semibold tabular-nums">{reais(cents)}</dd>
              <dd className="text-muted-foreground">{help}</dd>
            </div>
          ),
      )}
    </dl>
  );
}

export function RentalFilters({
  value,
  counts,
  onChange,
}: {
  value: RentalFilter;
  // Undefined while they load.
  counts: Record<Exclude<RentalFilter, "all">, number> | undefined;
  onChange: (filter: RentalFilter) => void;
}) {
  return (
    <RadioField
      legend="Mostrar"
      value={value}
      onValueChange={(filter) => onChange(filter as RentalFilter)}
      options={[
        { value: "all", label: "Todos" },
        { value: "late", label: counts ? `Em atraso (${counts.late})` : "Em atraso", description: "De todos os meses" },
        { value: "toTransfer", label: counts ? `A repassar (${counts.toTransfer})` : "A repassar", description: "De todos os meses" },
      ]}
      className="flex flex-wrap gap-x-6 gap-y-0"
    />
  );
}

export function emptyText(filter: RentalFilter, month: string) {
  if (filter === "late") return "Nenhum aluguel em atraso.";
  if (filter === "toTransfer") return "Nada para repassar agora.";
  return `Nenhum aluguel vence em ${monthText(month)}.`;
}

// Never the name of a person: only the property.
export function MonthRentalList({ rentals }: { rentals: MonthRental[] }) {
  return (
    <ul className="divide-y">
      {rentals.map((rental) => {
        const { month, rentalId } = rental.month;
        return (
          <li key={`${rentalId} ${month}`}>
            <Link
              href={monthPath(rental)}
              className="block space-y-1 rounded-md py-3 text-sm wrap-anywhere outline-offset-2 focus-visible:outline-2 focus-visible:outline-ring"
            >
              <span className="block font-semibold text-primary underline">{rental.title}</span>{" "}
              <span className="block text-muted-foreground">{rental.code}</span>{" "}
              <span className="block space-y-1 tabular-nums">
                <MonthLines month={rental.month} />
              </span>
            </Link>
          </li>
        );
      })}
    </ul>
  );
}
