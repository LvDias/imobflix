import { BellOff, CircleAlert } from "lucide-react";
import { businessDate } from "@/components/shared/business-date";
import { formatMoney } from "@/components/shared/money";
import { StatusBadge, type Status } from "@/components/shared/status-badge";
import { chargeStatuses } from "../../shared/statuses";
import type { Charge } from "../api/charges";
import { shownDate } from "../../shared/periods";

const withoutResponsible: Status = { label: "Sem responsável", icon: CircleAlert, tone: "destructive" };
const withoutNotice: Status = { label: "Sem aviso", icon: BellOff, tone: "muted" };

export const frequencies = { monthly: "Mensal", yearly: "Anual" };

export const isDeactivated = ({ is_active, status }: Charge) => !is_active && status !== "ended";

export function dueText({ next_due_date }: Charge) {
  if (!next_due_date) return "";
  const today = businessDate();
  if (next_due_date === today) return "Vence hoje";
  return `${next_due_date < today ? "Venceu" : "Vence"} em ${shownDate(next_due_date)}`;
}

// The expense of the due date that a payment names entered by itself and still waits.
export const isWaiting = ({ waiting, next_due_date }: Charge) =>
  Boolean(next_due_date && waiting?.some((date) => date.slice(0, 7) === next_due_date.slice(0, 7)));

export const paidUntilText = ({ paid_until }: Charge) =>
  paid_until ? `Pago até ${shownDate(paid_until)}` : "Pago até: não informado";

export const lateText = ({ late_count, late_total }: Charge) =>
  `${late_count} em atraso · R$ ${formatMoney(late_total)}`;

export const endedText = ({ ended_on, late_total }: Charge) =>
  `Encerrada em ${shownDate(ended_on ?? "")}${late_total > 0 ? ` · R$ ${formatMoney(late_total)} em atraso` : ""}`;

export function ChargeBadges({ charge }: { charge: Charge }) {
  const warns = charge.is_active && charge.notify;
  return (
    <div className="space-y-1">
      <div className="flex flex-wrap gap-1">
        <StatusBadge status={chargeStatuses[isDeactivated(charge) ? "inactive" : charge.status]} />
        {!charge.notify && <StatusBadge status={withoutNotice} />}
        {!charge.responsible && <StatusBadge status={withoutResponsible} />}
      </div>
      {!charge.responsible && warns && (
        <p className="text-sm text-muted-foreground">Os avisos vão para o titular.</p>
      )}
    </div>
  );
}
