"use client";

import { ChevronLeft, ChevronRight } from "lucide-react";
import { createParser, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { isValidDate } from "@/components/shared/business-date";
import { Delayed } from "@/components/shared/delayed";
import { Button } from "@/components/ui/button";
import { localDateTime } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { ResultMessage } from "@/features/customers/shared/components/result-message";
import { useBirthdays, useFollowUpsOfPeriod } from "../api/use-agenda";
import { daysOf, eventsByDay, moveBy, titleOf, type CalendarView as View } from "./calendar-days";
import { CalendarHours } from "./calendar-hours";
import { CalendarMonth, countText, PhoneMonth } from "./calendar-month";
import { SoundRemindersButton } from "./sound-reminders";

const views: [View, string, string, string][] = [
  ["mes", "Mês", "Mês anterior", "Próximo mês"],
  ["semana", "Semana", "Semana anterior", "Próxima semana"],
  ["dia", "Dia", "Dia anterior", "Próximo dia"],
];

const address = {
  visao: parseAsStringLiteral(["mes", "semana", "dia"]),
  // After the year 9999 the dates no longer compare as text, and the days of a period would never end.
  data: createParser({ parse: (value) => (isValidDate(value) && value < "2200" ? value : null), serialize: String }),
};

// The same width as `md:`, which also follows the size of the text.
const wide = "(min-width: 48rem)";
// Six weeks with three events in a day, and what is above them, without rolling the page.
const tall = "(min-height: 56rem)";

function useMedia(query: string) {
  const subscribe = useCallback(
    (onChange: () => void) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", onChange);
      return () => media.removeEventListener("change", onChange);
    },
    [query],
  );
  return useSyncExternalStore(subscribe, () => window.matchMedia(query).matches, () => true);
}

function useNow() {
  const [now, setNow] = useState(() => localDateTime());
  useEffect(() => {
    const id = setInterval(() => setNow(localDateTime()), 30_000);
    return () => clearInterval(id);
  }, []);
  return now;
}

export function CalendarView({ assignee }: { assignee: string | undefined }) {
  const [{ visao, data }, setAddress] = useQueryStates(address, { history: "push" });
  const isWide = useMedia(wide);
  const isTall = useMedia(tall);
  const now = useNow();
  const sectionRef = useRef<HTMLElement>(null);
  const titleRef = useRef<HTMLHeadingElement>(null);

  const view = visao ?? (isWide ? "semana" : "dia");
  const day = data ?? now.date;
  const days = daysOf(view, day);
  const period = { from: days[0] ?? day, to: days.at(-1) ?? day };
  const followUps = useFollowUpsOfPeriod(period, assignee);
  const birthdays = useBirthdays(true, period);
  const queries = [followUps, birthdays];
  const failed = queries.filter(({ isError }) => isError);
  const isLoaded = queries.every((query) => query.data);
  const events = eventsByDay(followUps.data ?? [], birthdays.data ?? []);
  const title = titleOf(view, day);
  const count = (followUps.data?.length ?? 0) + (birthdays.data?.length ?? 0);
  const [, , before, after] = views.find(([name]) => name === view) ?? views[0];
  const openDay = (next: string) => {
    void setAddress({ visao: "dia", data: next });
    titleRef.current?.focus();
  };

  return (
    <section
      ref={sectionRef}
      tabIndex={-1}
      aria-label="Calendário"
      aria-busy={queries.some(({ isLoading }) => isLoading)}
      className="space-y-4 md:flex md:grow md:flex-col"
    >
      <div className="flex flex-wrap items-center gap-2">
        <Button variant="outline" className="h-11 md:h-9" onClick={() => void setAddress({ data: null })}>
          Hoje
        </Button>
        <Button
          variant="outline"
          className="size-11 p-0 md:size-9"
          aria-label={before}
          onClick={() => void setAddress({ data: moveBy(view, day, -1) })}
        >
          <ChevronLeft aria-hidden />
        </Button>
        <Button
          variant="outline"
          className="size-11 p-0 md:size-9"
          aria-label={after}
          onClick={() => void setAddress({ data: moveBy(view, day, 1) })}
        >
          <ChevronRight aria-hidden />
        </Button>
        <div role="group" aria-label="Visão" className="flex flex-wrap gap-2 md:order-last md:ml-auto">
          {views.map(([name, label]) => (
            <Button
              key={name}
              variant={name === view ? "default" : "outline"}
              className="h-11 px-3 md:h-9"
              aria-pressed={name === view}
              onClick={() => void setAddress({ visao: name })}
            >
              {label}
            </Button>
          ))}
        </div>
        <SoundRemindersButton className="md:order-last" />
        <h2 ref={titleRef} tabIndex={-1} className="text-base font-semibold max-md:w-full">
          {title}
        </h2>
        {queries.some(({ isLoading }) => isLoading) && (
          <Delayed>
            <span className="text-sm text-muted-foreground">Carregando…</span>
          </Delayed>
        )}
      </div>
      {failed.length > 0 && (
        <LoadFailure
          retrying={failed.some(({ isFetching }) => isFetching)}
          onRetry={() => {
            sectionRef.current?.focus();
            for (const query of failed) void query.refetch();
          }}
        >
          {failed.some(({ isLoadingError }) => isLoadingError)
            ? "Não foi possível carregar sua agenda."
            : "Não foi possível atualizar sua agenda."}
        </LoadFailure>
      )}
      <ResultMessage
        scope={`${view} ${period.from} ${assignee}`}
        text={isLoaded ? `${title}: ${countText(count).toLowerCase()}.` : undefined}
      />
      {view !== "mes" && <CalendarHours days={days} events={events} now={now} onOpenDay={openDay} landingRef={titleRef} />}
      {view === "mes" && isWide && (
        <CalendarMonth
          days={days}
          day={day}
          today={now.date}
          events={events}
          shownInDay={isTall ? 3 : 2}
          onOpenDay={openDay}
          landingRef={titleRef}
        />
      )}
      {view === "mes" && !isWide && (
        <PhoneMonth
          days={days}
          day={day}
          today={now.date}
          events={events}
          isLoaded={isLoaded}
          onOpenDay={(next) => void setAddress({ data: next }, { history: "replace" })}
        />
      )}
    </section>
  );
}
