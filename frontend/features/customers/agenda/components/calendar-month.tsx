"use client";

import { useId, useRef } from "react";
import { cn } from "cn";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import { listClass } from "@/features/customers/shared/components/list-class";
import { BirthdayItem } from "./birthday-item";
import { dayText, weekdayLetter, weekdayText, type CalendarEvent } from "./calendar-days";
import { EventCard } from "./calendar-event";
import { MoreOfDay, OpenDay } from "./calendar-hours";
import { NewOfDayButton, useNewAt } from "./new-at";

const dotsInDay = 3;

type Month = {
  days: string[];
  // Any day of the month: the grid also has the ends of the ones beside it.
  day: string;
  today: string;
  events: Map<string, CalendarEvent[]>;
  onOpenDay: (day: string) => void;
};

export const countText = (count: number) =>
  count === 0 ? "Nenhum compromisso" : `${count} ${count === 1 ? "compromisso" : "compromissos"}`;

function Weekdays({ days, text }: { days: string[]; text: (day: string) => string }) {
  // Every day already says its own.
  return (
    <div aria-hidden className="grid grid-cols-7 border-b text-center text-xs text-muted-foreground">
      {days.slice(0, 7).map((day) => (
        <span key={day} className="py-1">
          {text(day)}
        </span>
      ))}
    </div>
  );
}

export function CalendarMonth({
  days,
  day: current,
  today,
  events,
  shownInDay,
  onOpenDay,
  landingRef,
}: Month & { shownInDay: number; landingRef: React.RefObject<HTMLElement | null> }) {
  const newAt = useNewAt(landingRef);
  return (
    <div className="flex grow flex-col border-l">
      <Weekdays days={days} text={weekdayText} />
      <ul className="grid grow auto-rows-fr grid-cols-7">
        {days.map((day) => {
          const all = events.get(day) ?? [];
          const shown = all.length > shownInDay ? all.slice(0, shownInDay - 1) : all;
          return (
            <li
              key={day}
              data-day={day}
              className="flex min-h-20 min-w-0 cursor-pointer flex-col items-start gap-0.5 border-r border-b p-0.5"
              onClick={({ target, currentTarget }) => {
                if (target === currentTarget) newAt(day);
              }}
            >
              <OpenDay
                day={day}
                isToday={day === today}
                onOpen={onOpenDay}
                className={cn("md:h-6 md:min-w-7", day !== today && day.slice(0, 7) !== current.slice(0, 7) && "text-muted-foreground")}
              >
                {Number(day.slice(8))}
              </OpenDay>
              {shown.map((event) => (
                <EventCard key={`${event.kind}-${event.id}`} event={event} landingRef={landingRef} />
              ))}
              <MoreOfDay day={day} count={all.length - shown.length} onOpen={onOpenDay} />
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export function PhoneMonth({ days, day: chosen, today, events, isLoaded, onOpenDay: choose }: Month & { isLoaded: boolean }) {
  const id = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const ofDay = events.get(chosen) ?? [];
  return (
    <div className="space-y-6">
      <div>
        <Weekdays days={days} text={weekdayLetter} />
        <ul className="grid grid-cols-7">
          {days.map((day) => {
            const count = events.get(day)?.length ?? 0;
            return (
              <li key={day}>
                <button
                  type="button"
                  aria-pressed={day === chosen}
                  aria-current={day === today ? "date" : undefined}
                  aria-label={isLoaded ? `${dayText(day)}, ${countText(count).toLowerCase()}` : dayText(day)}
                  className={cn(
                    "flex min-h-12 w-full flex-col items-center justify-center rounded-md text-sm tabular-nums focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring",
                    day.slice(0, 7) !== chosen.slice(0, 7) && "text-muted-foreground",
                    day === today && "font-semibold underline underline-offset-4",
                    day === chosen && "bg-primary font-semibold text-primary-foreground",
                  )}
                  onClick={() => choose(day)}
                >
                  {Number(day.slice(8))}
                  <span aria-hidden className="flex h-2 items-center gap-0.5">
                    {Array.from({ length: Math.min(count, dotsInDay) }, (_, index) => (
                      <span key={index} className="size-1 rounded-full bg-current" />
                    ))}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </div>
      <section aria-labelledby={id} className="space-y-3">
        <h3 id={id} ref={headingRef} tabIndex={-1} className="text-base font-semibold">
          {dayText(chosen)}
        </h3>
        {isLoaded && ofDay.length === 0 && <p className="text-sm text-muted-foreground">Nenhum compromisso neste dia.</p>}
        {ofDay.length > 0 && (
          <ul className={listClass}>
            {ofDay.map((event) => {
              if (event.kind === "birthday") return <BirthdayItem key={`birthday-${event.id}`} birthday={event.birthday} />;
              if (!event.followUp.is_completed) {
                return <FollowUpItem key={event.id} followUp={event.followUp} headingRef={headingRef} reach />;
              }
              return (
                <li key={event.id} className="py-3">
                  <EventCard event={event} isTall landingRef={headingRef} />
                </li>
              );
            })}
          </ul>
        )}
        <NewOfDayButton day={chosen} landingRef={headingRef}>
          Novo follow-up
        </NewOfDayButton>
      </section>
    </div>
  );
}
