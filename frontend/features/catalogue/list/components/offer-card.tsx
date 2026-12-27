import Link from "next/link";
import { useId } from "react";
import { propertyStatuses } from "@/components/shared/property-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { CataloguePhoto } from "../../shared/components/catalogue-photo";
import { brokerText, cardPrice, mainFeatures, type Card } from "../../shared/text";

export function OfferCard({ offer }: { offer: Card }) {
  const id = useId();
  const price = cardPrice(offer.price_cents);
  const features = mainFeatures(offer);
  return (
    <Link
      href={`/imoveis/catalogo/${offer.id}`}
      aria-label={`${offer.title}, ${price}, ${offer.district}`}
      aria-describedby={offer.is_reserved ? `${id}-reserved ${id}` : id}
      className="flex h-full flex-col overflow-hidden rounded-xl border bg-card text-sm text-card-foreground hover:bg-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
    >
      <div className="relative">
        <CataloguePhoto
          photo={offer.cover}
          sizes="(min-width: 1280px) 20rem, (min-width: 768px) 50vw, 100vw"
          className="aspect-4/3 w-full"
        />
        {offer.is_reserved && (
          <span id={`${id}-reserved`} className="absolute top-2 left-2 rounded-full bg-background">
            <StatusBadge status={propertyStatuses.reserved} />
          </span>
        )}
      </div>
      <div className="space-y-1 p-4 wrap-anywhere">
        <p className="text-base font-semibold tabular-nums">{price}</p>
        <p className="line-clamp-2 large-text:line-clamp-none">{offer.title}</p>
        <p className="text-muted-foreground">
          {offer.district}, {offer.city}
        </p>
        <div id={id} className="space-y-1">
          {features && <p className="tabular-nums">{features}</p>}
          <p className="text-muted-foreground">De {brokerText(offer.captor)}</p>
        </div>
      </div>
    </Link>
  );
}
