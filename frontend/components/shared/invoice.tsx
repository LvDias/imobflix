import { CircleAlert, CircleCheck, CircleDashed, Lock } from "lucide-react";
import type { components } from "@/lib/api/schema";
import { formatDay } from "./business-date";
import { Money } from "./money-text";
import { StatusBadge, type Status } from "./status-badge";

// What Financeiro and the panel both say of the invoice of a credit card.
type Invoice = components["schemas"]["InvoiceSummaryDto"];

export const invoiceStatuses = {
  open: { label: "Aberta", icon: CircleDashed, tone: "muted" },
  closed: { label: "Fechada", icon: Lock, tone: "warning" },
  late: { label: "Atrasada", icon: CircleAlert, tone: "destructive" },
  paid: { label: "Paga", icon: CircleCheck, tone: "success" },
} satisfies Record<NonNullable<Invoice["status"]>, Status>;

export function invoiceName({ due_on }: Pick<Invoice, "due_on">) {
  const month = new Date(due_on).toLocaleDateString("pt-BR", { month: "long", timeZone: "UTC" });
  return `fatura de ${month} de ${due_on.slice(0, 4)}`;
}

export const invoiceDays = ({ closing_on, due_on }: Pick<Invoice, "closing_on" | "due_on">) =>
  `Fecha em ${formatDay(closing_on)} · ${`Vence em ${formatDay(due_on)}`.replaceAll(" ", "\u00a0")}`;

export function InvoiceBadge({ invoice: { status } }: { invoice: Pick<Invoice, "status"> }) {
  return status ? <StatusBadge status={invoiceStatuses[status]} /> : null;
}

export function InvoiceAmount({ invoice: { total, pending, settled } }: { invoice: Pick<Invoice, "total" | "pending" | "settled"> }) {
  if (pending === 0 || settled === 0) {
    return (
      <p className="text-xl font-semibold wrap-anywhere large-text:text-lg">
        <Money cents={total} />
      </p>
    );
  }
  return (
    <p className="text-sm">
      <Money cents={pending} className="text-xl font-semibold wrap-anywhere large-text:text-lg" /> a pagar de <Money cents={total} />. O restante já foi
      pago.
    </p>
  );
}

export function LimitExceeded({ available }: { available: number }) {
  if (available >= 0) return null;
  return (
    <p className="flex items-center gap-1.5 text-sm font-semibold">
      <CircleAlert className="size-4 shrink-0 text-destructive" aria-hidden />
      Limite ultrapassado
    </p>
  );
}

export function LimitLeft({ available, limit }: { available: number; limit: number }) {
  return (
    <>
      <LimitExceeded available={available} />
      <p className="text-sm">
        Disponível <Money cents={available} /> de <Money cents={limit} />
      </p>
    </>
  );
}
