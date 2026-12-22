"use client";

import { Cake } from "lucide-react";
import { useId, useRef } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { nearDay } from "@/features/customers/shared/components/dates";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import type { Birthday, useBirthdays } from "../api/use-agenda";
import { BirthdayItem } from "./birthday-item";
import { listClass } from "@/features/customers/shared/components/list-class";

const weekday = new Intl.DateTimeFormat("pt-BR", { timeZone: "UTC", weekday: "long" });

function dayTitle(date: string) {
  const near = nearDay(date);
  return near.includes("/") ? `${near.slice(0, 5)}, ${weekday.format(new Date(date))}` : near;
}

function byDay(birthdays: Birthday[]) {
  const days = new Map<string, Birthday[]>();
  for (const birthday of birthdays) {
    days.set(birthday.birthday_on, [...(days.get(birthday.birthday_on) ?? []), birthday]);
  }
  return [...days];
}

export function BirthdaysView({
  query: { data, isFetching, isLoadingError, refetch },
}: {
  query: ReturnType<typeof useBirthdays>;
}) {
  const id = useId();
  const viewRef = useRef<HTMLElement>(null);
  return (
    <section ref={viewRef} tabIndex={-1} aria-label="Aniversários" className="space-y-6">
      {!data && !isLoadingError && <LoadingRows rows={6} />}
      {isLoadingError && (
        <ErrorState
          description="Não foi possível carregar sua agenda."
          retrying={isFetching}
          onRetry={() => {
            viewRef.current?.focus();
            void refetch();
          }}
        />
      )}
      {data?.length === 0 && (
        <EmptyState
          icon={Cake}
          title="Nenhum aniversário nos próximos 30 dias"
          description="Preencha a data de nascimento dos clientes para ver aqui."
        />
      )}
      {data &&
        byDay(data).map(([date, ofDay]) => (
          <section key={date} aria-labelledby={`${id}-${date}`} className="space-y-3">
            <h2 id={`${id}-${date}`} className="text-base font-semibold tabular-nums">
              {dayTitle(date)}
            </h2>
            <ul className={listClass}>
              {ofDay.map((birthday) => (
                <BirthdayItem key={birthday.id} birthday={birthday} />
              ))}
            </ul>
          </section>
        ))}
    </section>
  );
}
