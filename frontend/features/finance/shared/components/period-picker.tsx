"use client";

import Link from "next/link";
import { usePathname, useSearchParams } from "next/navigation";
import { useRef } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { cn } from "cn";
import { Button, buttonVariants } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import {
  capitalize,
  currentPeriod,
  firstYear,
  lastYear,
  monthName,
  movePeriod,
  wholeYear,
  type Period,
  type PeriodKind,
} from "../periods";
import { useFinanceAddress } from "./use-finance-address";

const months = Array.from({ length: 12 }, (_, index) => index + 1);

export function PeriodPicker({ kind, period }: { kind: PeriodKind; period: Period }) {
  const { setAddress } = useFinanceAddress();
  const groupRef = useRef<HTMLDivElement>(null);
  const today = currentPeriod(kind);
  const change = (next: Period) =>
    void setAddress(
      {
        ano: String(next.year),
        ...(kind !== "year" && { mes: next.wholeYear ? wholeYear : String(next.month) }),
        pagina: null,
      },
      { history: "push" },
    );
  const unit = period.wholeYear ? "ano" : "mês";
  const previous = movePeriod(period, -1);
  const next = movePeriod(period, 1);
  const isToday =
    period.year === today.year && period.wholeYear === today.wholeYear && period.month === today.month;
  const years = Array.from({ length: 21 }, (_, index) => today.year - 10 + index);
  if (!years.includes(period.year)) years.push(period.year);

  return (
    <div className="flex flex-wrap items-center gap-x-2 md:shrink-0 md:flex-nowrap">
      <div ref={groupRef} role="group" aria-label="Período" className="flex w-full items-center gap-1.5 large-text:flex-wrap md:w-auto md:gap-2">
        <Button
          variant="outline"
          size="icon"
          className="size-11 md:size-9"
          aria-label={unit === "mês" ? "Mês anterior" : "Ano anterior"}
          disabled={previous.year < firstYear}
          onClick={() => change(previous)}
        >
          <ChevronLeft aria-hidden />
        </Button>
        {kind !== "year" && (
          <div className="min-w-0 flex-1 large-text:basis-1/2 md:w-36 md:flex-none">
            <NativeSelect
              aria-label="Mês"
              value={period.wholeYear ? wholeYear : period.month}
              onChange={({ target: { value } }) =>
                change(
                  value === wholeYear
                    ? { ...period, wholeYear: true }
                    : { ...period, month: Number(value), wholeYear: false },
                )
              }
            >
              {kind === "month-or-year" && <NativeSelectOption value={wholeYear}>Ano todo</NativeSelectOption>}
              {months.map((month) => (
                <NativeSelectOption key={month} value={month}>
                  {capitalize(monthName(month))}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          </div>
        )}
        <div className={kind === "year" ? "min-w-0 flex-1 md:w-24 md:flex-none" : "w-24 shrink-0 large-text:w-auto large-text:min-w-0 large-text:shrink large-text:grow large-text:basis-1/2 md:w-24"}>
          <NativeSelect
            aria-label="Ano"
            value={period.year}
            onChange={(event) => change({ ...period, year: Number(event.target.value) })}
          >
            {years
              .sort((a, b) => a - b)
              .map((year) => (
                <NativeSelectOption key={year} value={year}>
                  {year}
                </NativeSelectOption>
              ))}
          </NativeSelect>
        </div>
        <Button
          variant="outline"
          size="icon"
          className="size-11 md:size-9"
          aria-label={unit === "mês" ? "Próximo mês" : "Próximo ano"}
          disabled={next.year > lastYear}
          onClick={() => change(next)}
        >
          <ChevronRight aria-hidden />
        </Button>
      </div>
      {!isToday && <TodayLink onOpen={() => groupRef.current?.querySelector("select")?.focus()} />}
    </div>
  );
}

function TodayLink({ onOpen }: { onOpen: () => void }) {
  const { setAddress } = useFinanceAddress();
  const pathname = usePathname();
  const search = new URLSearchParams(useSearchParams());
  for (const name of ["ano", "mes", "pagina"]) search.delete(name);
  return (
    <Link
      href={search.size > 0 ? `${pathname}?${search}` : pathname}
      scroll={false}
      onNavigate={(event) => {
        // The address of the link is drawn a little after the book changes, and would bring the other book back.
        event.preventDefault();
        onOpen();
        void setAddress({ ano: null, mes: null, pagina: null }, { history: "push" });
      }}
      className={cn(buttonVariants({ variant: "link" }), "h-11 px-0 md:h-9 md:px-2")}
    >
      Ir para hoje
    </Link>
  );
}
