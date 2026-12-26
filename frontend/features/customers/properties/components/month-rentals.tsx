"use client";

import Link from "next/link";
import { useRef } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { Fold } from "@/components/shared/fold";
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

type Sum = [name: string, cents: number, help: string];

export function MonthSumsList({
  sums,
  hasToCheck,
  showsOthers,
  onToggleOthers,
}: {
  sums: MonthSums;
  hasToCheck: boolean;
  // Kept by the page: this list leaves while another month loads.
  showsOthers: boolean;
  onToggleOthers: () => void;
}) {
  const { ofOwners, feeToReceive } = sums;
  const main: Sum[] = [
    ["A receber", sums.toReceive, "Neste mês."],
    ["Em atraso", sums.late, "De todos os meses."],
  ];
  // Money out of its place asks for something: never inside the fold.
  if (sums.advanced > 0) main.push(["Adiantado por você", sums.advanced, "Já repassado antes de receber."]);
  if (sums.paidInExcess > 0) {
    main.push(["Pago a mais por inquilinos", sums.paidInExcess, "Precisa ser devolvido ou combinado."]);
  }
  const others: Sum[] = [];
  const summary: string[] = [];
  if (ofOwners !== null) {
    others.push([
      "De proprietários com você",
      ofOwners,
      "Recebido e ainda não repassado, de todos os meses. Confira com o seu extrato.",
    ]);
    summary.push(`De proprietários com você: ${reais(ofOwners)}`);
  }
  if (feeToReceive !== null) {
    others.push([
      "Taxa a receber",
      feeToReceive,
      "De todos os meses em que o inquilino já pagou ao proprietário. Uma parte pode estar também em Em atraso: não some os dois.",
    ]);
    if (feeToReceive > 0) summary.push(`Taxa a receber: ${reais(feeToReceive)} (pode já estar em Em atraso)`);
    else if (ofOwners === null) summary.push(`Taxa a receber: ${reais(0)}`);
  }
  const ofOwnersTitle = feeToReceive === null ? "Dinheiro dos proprietários" : "Dinheiro dos proprietários e sua taxa";
  const othersTitle = ofOwners === null ? "Sua taxa" : ofOwnersTitle;
  return (
    <div className="space-y-4">
      <SumList sums={main} />
      <p className="text-sm text-muted-foreground">
        Do que o inquilino paga direto ao proprietário, conta só a sua taxa.
        {hasToCheck && " Dos meses a conferir, só o que falta pelo contrato."}
      </p>
      {others.length > 0 && (
        <Fold
          title={othersTitle}
          summary={summary.join(" · ")}
          isOpen={showsOthers}
          onToggle={onToggleOthers}
        >
          <SumList sums={others} />
        </Fold>
      )}
    </div>
  );
}

function SumList({ sums }: { sums: Sum[] }) {
  return (
    <dl className="grid grid-cols-[repeat(auto-fit,minmax(min(9.5rem,100%),1fr))] gap-4 text-sm sm:grid-cols-2 lg:grid-cols-4">
      {sums.map(([name, cents, help]) => (
        <div key={name} className="min-w-0 space-y-1 wrap-anywhere">
          <dt className="font-semibold">{name}</dt>
          <dd className="text-lg font-semibold tabular-nums">{reais(cents)}</dd>
          <dd className="text-muted-foreground">{help}</dd>
        </div>
      ))}
    </dl>
  );
}

const everyMonth: [Exclude<RentalFilter, "all">, string][] = [
  ["late", "Em atraso"],
  ["toTransfer", "A repassar"],
  ["feeToReceive", "Taxa a receber"],
  ["toCheck", "A conferir"],
];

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
      help="“Todos” é só do mês escolhido. As outras opções são de todos os meses."
      value={value}
      onValueChange={(filter) => onChange(filter as RentalFilter)}
      options={[
        { value: "all", label: "Todos" },
        ...everyMonth.map(([filter, name]) => ({
          value: filter,
          label: counts ? `${name} (${counts[filter]})` : name,
        })),
      ]}
      className="flex flex-wrap gap-x-6 gap-y-0"
    />
  );
}

export function emptyText(filter: RentalFilter, month: string) {
  if (filter === "late") return "Nenhum aluguel em atraso.";
  if (filter === "toTransfer") return "Nada para repassar agora.";
  if (filter === "feeToReceive") return "Nenhuma taxa a receber agora.";
  if (filter === "toCheck") return "Nenhum mês a conferir.";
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
