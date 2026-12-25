import Link from "next/link";
import { useId } from "react";
import { Card } from "@/components/ui/card";
import type { HeldCustomer, HeldDeal } from "../api/use-departure";
import { dealName, firstOnesText, reasonText, unseenCustomer, unseenDeal } from "./departure-texts";

export function Section({
  title,
  children,
  ref,
}: {
  title: string;
  children: React.ReactNode;
  ref?: React.Ref<HTMLHeadingElement>;
}) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="space-y-3">
      <h2 ref={ref} id={id} tabIndex={-1} className="text-lg font-semibold">
        {title}
      </h2>
      {children}
    </section>
  );
}

// `who`: the name of the person who is being removed; without it, the reader is the one who leaves.
export function HeldDeals({ deals, who }: { deals: HeldDeal[]; who?: string }) {
  return (
    <Card className="py-0">
      <ul className="divide-y px-4">
        {deals.map((deal) => (
          <li key={deal.id} className="space-y-1 py-4 text-sm wrap-anywhere">
            <h3 className="font-semibold">{deal.is_seen ? dealName(deal.property_title) : unseenDeal}</h3>
            {deal.contact && (
              <p>
                {who ? (
                  <Link
                    href={`/clientes/${deal.contact.id}`}
                    className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
                  >
                    {deal.contact.name}
                  </Link>
                ) : (
                  deal.contact.name
                )}
              </p>
            )}
            {/* The API does not tell one from the other. */}
            {!deal.contact && <p>{who ? "Cliente que saiu da imobiliária ou sem cliente informado." : unseenCustomer}</p>}
            {deal.reasons.map((reason) => (
              <p key={reason.reason}>{reasonText(reason, who ?? "Você")}</p>
            ))}
            {!deal.customer_is_mine && (
              <p className="text-muted-foreground">
                {(deal.contact || !who) && "Cliente da imobiliária. "}O negócio continua {who ? "aqui" : "lá"} mesmo depois do prazo.
              </p>
            )}
          </li>
        ))}
      </ul>
    </Card>
  );
}

// Only the deals that the reader can open; the API leaves out a customer without any.
export function OtherDeals({ customers, total, who }: { customers: HeldCustomer[]; total: number; who?: string }) {
  const rest = firstOnesText(customers.length, total);
  return (
    <div className="space-y-4 text-sm wrap-anywhere">
      {customers.map(({ id, name, other_deals, other_deals_total }) => {
        const others = firstOnesText(other_deals.length, other_deals_total);
        return (
          <div key={id} className="space-y-1">
            <p id={`outros-${id}`}>
              Outros negócios de {name}, que também saem da imobiliária agora{!who && " e chegam com o cliente"}:
            </p>
            <ul aria-labelledby={`outros-${id}`} className="list-disc space-y-1 pl-5">
              {other_deals.map((deal) => (
                <li key={deal.id}>{dealName(deal.property_title)}</li>
              ))}
            </ul>
            {others && <p className="text-muted-foreground">{others}</p>}
          </div>
        );
      })}
      {rest && <p className="text-muted-foreground">{rest}</p>}
    </div>
  );
}
