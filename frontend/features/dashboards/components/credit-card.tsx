import Link from "next/link";
import { InvoiceAmount, InvoiceBadge, invoiceDays, invoiceName, LimitExceeded, LimitLeft } from "@/components/shared/invoice";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import type { Numbers } from "../api/use-dashboard";
import type { Card } from "../catalog";

/** What the screen Cartões says of one credit card. */
export function CreditCardNumbers({ card, credit, isBrief }: { card: Card; credit: NonNullable<Numbers["credit_card"]>; isBrief: boolean }) {
  const { name, limit, available, invoice } = credit;
  if (card.measures?.[0] === "available") {
    return (
      <div className="space-y-1">
        <p className="text-sm wrap-anywhere">{name}</p>
        <p className="text-2xl font-semibold wrap-anywhere large-text:text-lg">
          <Money cents={available} />
        </p>
        <LimitExceeded available={available} />
        <p className="text-xs text-muted-foreground">
          de <Money cents={limit} />
        </p>
      </div>
    );
  }
  const { book_id, card_id } = card.filter ?? {};
  const address = new URLSearchParams({ livro: book_id ?? "", cartao: card_id ?? "", fatura: invoice.closing_on });
  return (
    <div className="flex flex-wrap gap-x-12 gap-y-3">
      <div className="min-w-0 flex-[1_1_14rem] space-y-1">
        <p className="text-sm wrap-anywhere">{name}</p>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <p className="text-sm font-medium first-letter:uppercase">{invoiceName(invoice)}</p>
          <InvoiceBadge invoice={invoice} />
        </div>
        <InvoiceAmount invoice={invoice} />
        <p className="text-xs text-muted-foreground tabular-nums">{invoiceDays(invoice)}</p>
      </div>
      <div className="min-w-0 flex-[1_1_12rem] space-y-2">
        <LimitLeft available={available} limit={limit} />
        {!isBrief && (
          <Button asChild variant="outline" className="h-11 md:h-9">
            <Link href={`/financeiro/cartoes?${address}`} aria-label={`Ver faturas de ${name}`}>
              Ver faturas
            </Link>
          </Button>
        )}
      </div>
    </div>
  );
}
