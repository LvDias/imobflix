import { cn } from "cn";
import { CalendarClock, CircleAlert, Hourglass, ListChecks, Users } from "lucide-react";
import { formatMoney } from "@/components/shared/money";
import { dueText, formatDay, hasPassedToday } from "@/features/customers/shared/components/dates";
import { isRental, lossReasonsOf } from "@/features/customers/shared/components/history-text";
import { HeldBadge } from "@/features/customers/shared/components/hold";
import { LabelBadges, maxLabelsInCard } from "@/features/customers/shared/components/label-badge";
import type { DealCard } from "../api/use-deals";

const maxPeople = 3;

export const shortMoney = (cents: number) => `R$ ${formatMoney(cents).replace(/,00$/, "")}`;

export function highlightBorder({ is_late, stopped_days }: DealCard) {
  if (is_late) return "border-l-[3px] border-l-destructive";
  return typeof stopped_days === "number" && "border-l-[3px] border-l-warning";
}

export function Highlights({ deal: { held_until, is_late, stopped_days, possible_duplicate } }: { deal: DealCard }) {
  const stopped = typeof stopped_days === "number";
  if (!is_late && !stopped && !possible_duplicate && !held_until) return null;
  return (
    <p className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm font-semibold">
      {is_late && (
        <span className="inline-flex items-center gap-1 text-destructive">
          <CircleAlert className="size-4" aria-hidden />
          Atrasado
        </span>
      )}
      {stopped && (
        <span className="inline-flex items-center gap-1 text-warning">
          <Hourglass className="size-4" aria-hidden />
          Parado há {stopped_days} {stopped_days === 1 ? "dia" : "dias"}
        </span>
      )}
      {possible_duplicate && (
        <span className="inline-flex items-center gap-1">
          <Users className="size-4" aria-hidden />
          Pode ser repetido
        </span>
      )}
      <HeldBadge until={held_until} />
    </p>
  );
}

export function NextAction({ action }: { action: DealCard["next_action"] }) {
  if (!action) return <span className="text-muted-foreground">Sem próxima ação</span>;
  return (
    <span className="flex items-start gap-1">
      <CalendarClock className="mt-0.5 size-4 shrink-0" aria-hidden />
      <span className="min-w-0 wrap-anywhere">
        <span className="line-clamp-2">{action.action}</span>
        <time dateTime={action.due_on} className="text-muted-foreground tabular-nums">
          {dueText(action)}
        </time>
        {hasPassedToday(action) && (
          <>
            {" · "}
            <span className="font-semibold text-warning">Passou da hora</span>
          </>
        )}
      </span>
    </span>
  );
}

export function Outcome({ deal }: { deal: DealCard }) {
  const { closed_on, loss_reason } = deal;
  if (closed_on) {
    return (
      <span>
        {isRental(deal) ? "Alugado" : "Fechado"} em{" "}
        <time dateTime={closed_on} className="tabular-nums">
          {formatDay(closed_on)}
        </time>
      </span>
    );
  }
  return loss_reason && <span>Motivo: {lossReasonsOf(deal)[loss_reason]}</span>;
}

function initials(name: string) {
  const words = name.trim().split(/\s+/);
  const [first = ""] = words;
  const last = words.length > 1 ? words.at(-1) : undefined;
  return [first, last].map((word) => (word ? [...word][0] : "")).join("").toUpperCase();
}

// Who works alone would read the own name in every deal.
export const areAllOf = (me: string | undefined, deals: DealCard[]) =>
  deals.every(({ assignees }) => assignees.length === 1 && assignees[0]?.id === me);

export function People({ people }: { people: DealCard["assignees"] }) {
  if (people.length === 0) return <span className="text-muted-foreground">Sem responsável</span>;
  const names = people.map(({ name }) => name).join(", ");
  return (
    <span className="relative inline-flex" title={names}>
      <span className="sr-only">
        {people.length === 1 ? "Responsável" : "Responsáveis"}: {names}
      </span>
      <span aria-hidden className="inline-flex gap-1 text-xs font-semibold">
        {people.slice(0, maxPeople).map(({ id, name }) => (
          <span
            key={id}
            className="flex size-7 items-center justify-center rounded-full bg-secondary text-secondary-foreground"
          >
            {initials(name)}
          </span>
        ))}
        {people.length > maxPeople && (
          <span className="flex h-7 items-center text-muted-foreground">+{people.length - maxPeople}</span>
        )}
      </span>
    </span>
  );
}

export function DealDetails({
  deal,
  ended,
  hidesAssignees,
  actions,
}: {
  deal: DealCard;
  ended: boolean;
  hidesAssignees: boolean;
  actions?: React.ReactNode;
}) {
  const { property_title, value_cents, labels, checklist } = deal;
  return (
    <>
      {property_title && <p className="line-clamp-2 text-sm wrap-anywhere">{property_title}</p>}
      {/* The value and a short text share a line. A next action has two lines of its own. */}
      <div className="flex flex-wrap gap-x-3 gap-y-1 text-sm [&:not(:has(>:not(:empty)))]:hidden">
        {typeof value_cents === "number" && <p className="tabular-nums">{shortMoney(value_cents)}</p>}
        <div className={cn("empty:hidden", !ended && deal.next_action && "w-full")}>
          {ended ? <Outcome deal={deal} /> : <NextAction action={deal.next_action} />}
        </div>
      </div>
      {labels.length > 0 && (
        <div className="flex flex-wrap items-center gap-1">
          <LabelBadges labels={labels} max={maxLabelsInCard} />
        </div>
      )}
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
        {checklist.total > 0 && (
          <span className="inline-flex items-center gap-1 tabular-nums">
            <ListChecks className="size-4" aria-hidden />
            <span aria-hidden>
              {checklist.done}/{checklist.total}
            </span>
            <span className="sr-only">
              {checklist.done} de {checklist.total} itens feitos
            </span>
          </span>
        )}
        {!hidesAssignees && <People people={deal.assignees} />}
        {actions}
      </div>
    </>
  );
}
