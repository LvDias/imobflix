import { Money } from "@/components/shared/money-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { invoiceStatuses } from "../../shared/statuses";
import type { InvoiceSummary } from "../api/invoices";

export function InvoiceBadge({ invoice: { status } }: { invoice: InvoiceSummary }) {
  return status ? <StatusBadge status={invoiceStatuses[status]} /> : null;
}

export function InvoiceAmount({ invoice: { total, pending, settled } }: { invoice: InvoiceSummary }) {
  if (pending === 0 || settled === 0) {
    return (
      <p className="text-xl font-semibold">
        <Money cents={total} />
      </p>
    );
  }
  return (
    <p className="text-sm">
      <Money cents={pending} className="text-xl font-semibold" /> a pagar de <Money cents={total} />. O restante já foi
      pago.
    </p>
  );
}
