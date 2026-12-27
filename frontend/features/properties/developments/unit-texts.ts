import { CircleCheck, CircleOff, Clock, TriangleAlert } from "lucide-react";
import { formatDay, localDateTime } from "@/components/shared/dates";
import type { Status } from "@/components/shared/status-badge";
import type { Unit, UnitHistoryEntry } from "./api/use-units";

export const dealEnded = "O negócio desta reserva não está mais aberto.";

const reserved: Status = { label: "Reservada", icon: Clock, tone: "warning" };
export const situations: Record<Unit["situation"], Status> = {
  available: { label: "Disponível", icon: CircleCheck, tone: "success" },
  reserved,
  deal_ended: reserved,
  expired: { label: "Reserva vencida", icon: TriangleAlert, tone: "warning" },
  sold: { label: "Vendida", icon: CircleOff, tone: "muted" },
};

export function dayAndTime(instant: string) {
  const { date, time } = localDateTime(instant);
  return `${formatDay(date)} às ${time}`;
}

export function situationText({ checked_on, reservation, situation }: Unit) {
  if (situation === "available") return `Conferida em ${formatDay(checked_on)}`;
  if (situation === "deal_ended") return dealEnded;
  if (!reservation || situation === "sold") return undefined;
  return `${situation === "expired" ? "Venceu em" : "Até"} ${dayAndTime(reservation.ends_at)}`;
}

export function historyText({ from_ends_at: from, kind, to_ends_at: to }: UnitHistoryEntry) {
  const texts: Record<UnitHistoryEntry["kind"], string> = {
    added: "Unidade adicionada",
    changed: "Dados alterados",
    checked: "Conferida com a construtora",
    reserved: to ? `Reservada até ${dayAndTime(to)}` : "Reservada",
    renewed: from && to ? `Reserva renovada: de ${dayAndTime(from)} para ${dayAndTime(to)}` : "Reserva renovada",
    released: "Reserva liberada",
    replaced: "Reserva anterior encerrada",
    sold: "Marcada como vendida",
    sale_undone: "Venda desfeita",
    removed: "Unidade removida",
    restored: "Unidade restaurada",
  };
  return texts[kind];
}
