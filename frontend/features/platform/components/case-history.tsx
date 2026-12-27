import { formatDateTime } from "@/components/shared/date-time";
import type { CaseEvent } from "../api/use-checks";
import { creciOf, reasonTexts, sourceTexts } from "./check-texts";

function eventText({ event, reason, message, source }: CaseEvent) {
  const why = message || reasonTexts[reason ?? ""] || "";
  switch (event) {
    case "asked":
      return "Pediu a conferência";
    case "card_opened":
      return "Foto da carteira aberta";
    case "approved":
      return ["Conferido", sourceTexts[source ?? ""]].filter(Boolean).join(": ");
    case "refused":
      return `Não conferido: ${why}`;
    default:
      return `Conferência suspensa: ${why}`;
  }
}

export function CaseHistory({ events }: { events: CaseEvent[] }) {
  return (
    <section className="space-y-3">
      <h2 className="text-lg font-semibold">Histórico</h2>
      <ul className="divide-y text-sm">
        {events.map((event) => (
          <li key={`${event.occurred_at}-${event.event}`} className="space-y-1 py-3 wrap-anywhere">
            <p>{eventText(event)}</p>
            <p className="text-muted-foreground tabular-nums">
              {formatDateTime(event.occurred_at)} · {creciOf(event)}
              {event.event !== "asked" && ` · por ${event.team_user_name ?? "alguém da equipe, com o cadastro apagado"}`}
            </p>
          </li>
        ))}
      </ul>
    </section>
  );
}
