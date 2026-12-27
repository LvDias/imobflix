"use client";

import { cn } from "cn";
import { Button } from "@/components/ui/button";
import { dayText, eventRem, hourRem, hoursOf, minutesOf, place, weekdayText, type CalendarEvent } from "./calendar-days";
import { EventCard } from "./calendar-event";
import { NewOfDayButton, useNewAt } from "./new-at";

const withoutTimeInWeek = 3;
const lanesInWeek = 3;

const clock = (hour: number) => `${String(hour).padStart(2, "0")}:00`;

export function CalendarHours({
  days,
  events,
  now,
  onOpenDay,
  landingRef,
}: {
  days: string[];
  events: Map<string, CalendarEvent[]>;
  now: { date: string; time: string };
  onOpenDay: (day: string) => void;
  landingRef: React.RefObject<HTMLElement | null>;
}) {
  const newAt = useNewAt(landingRef);
  const isWeek = days.length > 1;
  const columns = days.map((day) => {
    const all = events.get(day) ?? [];
    return { day, withoutTime: all.filter(({ time }) => !time), groups: place(all, isWeek ? lanesInWeek : undefined) };
  });
  const times = days.flatMap((day) => (events.get(day) ?? []).flatMap(({ time }) => time ?? []));
  const { first, last } = hoursOf(times, days.includes(now.date) ? now.time : undefined);
  const hours = Array.from({ length: last - first + 1 }, (_, index) => first + index);
  const lanes = Math.max(1, ...columns.flatMap(({ groups }) => groups.map((group) => group.lanes)));
  const topOf = (minutes: number) => `${((minutes - first * 60) / 60) * hourRem}rem`;
  const grid = { gridTemplateColumns: `3.5rem repeat(${days.length}, minmax(0, 1fr))` };

  return (
    <div className={cn("p-1", isWeek ? "max-md:overflow-x-auto" : "overflow-x-auto")}>
      <div
        className={cn("border-b", isWeek && "max-md:min-w-[52.5rem]")}
        style={isWeek || lanes === 1 ? undefined : { minWidth: `${3.5 + lanes * 5}rem` }}
      >
        {isWeek && (
          <div className="z-20 grid border-b bg-background lg:sticky lg:top-0" style={grid}>
            <span />
            {days.map((day) => (
              <OpenDay key={day} day={day} isToday={day === now.date} onOpen={onOpenDay}>
                <span className="font-normal">{weekdayText(day)}</span> {Number(day.slice(8))}
              </OpenDay>
            ))}
          </div>
        )}
        <div className="grid border-b" style={grid}>
          <span className="py-1 pr-1 text-xs text-muted-foreground">Sem horário</span>
          {columns.map(({ day, withoutTime }) => {
            const shown = isWeek && withoutTime.length > withoutTimeInWeek ? withoutTime.slice(0, withoutTimeInWeek - 1) : withoutTime;
            return (
              <div key={day} className="flex min-w-0 flex-col gap-1 border-l p-1">
                {shown.length > 0 && (
                  <ul className="space-y-1">
                    {shown.map((event) => (
                      <li key={`${event.kind}-${event.id}`}>
                        <EventCard event={event} landingRef={landingRef} />
                      </li>
                    ))}
                  </ul>
                )}
                <MoreOfDay day={day} count={withoutTime.length - shown.length} onOpen={onOpenDay} />
                <NewOfDayButton day={day} landingRef={landingRef} />
              </div>
            );
          })}
        </div>
        <div className="grid" style={grid}>
          <div>
            {hours.map((hour) => (
              <div key={hour} className="border-t pr-1 text-right text-xs text-muted-foreground tabular-nums first:border-t-0" style={{ height: `${hourRem}rem` }}>
                {clock(hour)}
              </div>
            ))}
          </div>
          {columns.map(({ day, groups }) => (
            <div
              key={day}
              data-day={day}
              className="relative cursor-pointer border-l"
              onClick={({ target, currentTarget, clientY }) => {
                if (target !== currentTarget) return;
                const { top, height } = currentTarget.getBoundingClientRect();
                const hour = first + Math.floor(((clientY - top) / height) * hours.length);
                newAt(day, clock(Math.min(Math.max(hour, first), last)));
              }}
            >
              {hours.slice(1).map((hour) => (
                <div key={hour} aria-hidden className="pointer-events-none absolute inset-x-0 border-t" style={{ top: topOf(hour * 60) }} />
              ))}
              {groups.length > 0 && (
                <ul>
                  {groups.flatMap(({ lanes, shown, more }, index) => {
                    const box = (start: number, lane: number) => ({
                      top: topOf(start),
                      height: `${eventRem}rem`,
                      left: `${(lane / lanes) * 100}%`,
                      width: `${100 / lanes}%`,
                    });
                    return [
                      ...shown.map(({ event, start, lane }) => (
                        <li key={event.id} className="absolute px-px" style={box(start, lane)}>
                          <EventCard event={event} isTall landingRef={landingRef} />
                        </li>
                      )),
                      more && (
                        <li key={`more-${index}`} className="absolute px-px" style={box(more.start, lanes - 1)}>
                          <MoreOfDay day={day} count={more.count} onOpen={onOpenDay} isTall />
                        </li>
                      ),
                    ];
                  })}
                </ul>
              )}
              {day === now.date && (
                <div
                  aria-hidden
                  data-now
                  className="pointer-events-none absolute inset-x-0 z-10 border-t-2 border-primary"
                  style={{ top: topOf(minutesOf(now.time)) }}
                />
              )}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

export function OpenDay({
  day,
  isToday,
  onOpen,
  className,
  children,
}: {
  day: string;
  isToday: boolean;
  onOpen: (day: string) => void;
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <Button
      variant={isToday ? "default" : "ghost"}
      className={cn("relative h-11 min-w-0 px-1 tabular-nums md:h-9", className)}
      aria-current={isToday ? "date" : undefined}
      onClick={() => onOpen(day)}
    >
      <span aria-hidden>{children}</span>
      <span className="sr-only">{dayText(day)}: ver o dia</span>
    </Button>
  );
}

export function MoreOfDay({
  day,
  count,
  onOpen,
  isTall = false,
}: {
  day: string;
  count: number;
  onOpen: (day: string) => void;
  isTall?: boolean;
}) {
  if (count === 0) return null;
  return (
    <Button
      variant="secondary"
      className={cn("h-11 w-full min-w-0 px-1 text-xs tabular-nums", !isTall && "md:h-7")}
      aria-label={`+${count} em ${dayText(day)}: ver o dia`}
      onClick={() => onOpen(day)}
    >
      +{count}
    </Button>
  );
}
