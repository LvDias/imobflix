import Link from "next/link";
import { Clock } from "lucide-react";
import { cn } from "cn";
import type { SiteLinks } from "../links";
import { mainNumbers } from "../text";
import type { ListingCard, Purpose } from "../types";
import { Amount } from "./amount";
import { SitePhoto } from "./site-photo";

export function ReservedBadge({ className }: { className?: string }) {
  return (
    <span className={cn("inline-flex items-center gap-1.5 bg-warning px-2.5 py-1 text-sm font-semibold text-warning-foreground", className)}>
      <Clock className="size-4" aria-hidden />
      Reservado
    </span>
  );
}

export function Price({ purpose, cents, label }: { purpose: Purpose; cents: number; label?: string }) {
  return (
    <span className="block">
      {label && <span className="block text-sm">{label} </span>}
      <Amount cents={cents} size="card" />
      {purpose === "rent" && <span className="inline-block text-sm"> por mês</span>}
    </span>
  );
}

type PropertyCardProps = {
  listing: ListingCard;
  links: SiteLinks;
  // The one of the list. Outside a list, every price says what it is for.
  purpose?: Purpose;
  isFirst?: boolean;
};

export function PropertyCard({ listing, links, purpose, isFirst }: PropertyCardProps) {
  const { sale, rent } = listing;
  const { area, bedrooms, parking } = mainNumbers(listing);
  const showsSale = sale && purpose !== "rent";
  const showsRent = rent && purpose !== "sale";
  return (
    <li className="min-w-0">
      <Link href={links.listing(listing.slug)} prefetch={false} className="group flex h-full flex-col">
        <span className="relative mb-3.5 block overflow-hidden bg-muted">
          <SitePhoto
            images={listing.cover.images}
            alt=""
            upTo={640}
            sizes="(min-width: 1024px) 24rem, (min-width: 640px) 50vw, 100vw"
            isFirst={isFirst}
            className="aspect-4/3 w-full"
          />
          {listing.is_reserved && <ReservedBadge className="absolute bottom-0 left-0" />}
        </span>{" "}
        <span className="grid gap-1">
          {showsSale && <Price purpose="sale" cents={sale.price_cents} label={purpose ? undefined : "Venda:"} />}{" "}
          {showsRent && <Price purpose="rent" cents={rent.rent_cents} label={purpose ? undefined : "Aluguel:"} />}{" "}
          {purpose && sale && rent && (
            <span className="text-sm">{purpose === "sale" ? "Também para alugar" : "Também à venda"}</span>
          )}
        </span>{" "}
        <span className="mt-1 line-clamp-2 font-semibold decoration-(--site-accent) decoration-2 underline-offset-[0.2em] group-hover:underline">
          {listing.title}
        </span>{" "}
        <span className="text-muted-foreground">
          {listing.district}, {listing.city}
        </span>{" "}
        <span className="mt-1 flex flex-wrap gap-x-4">
          {[area, bedrooms, parking].filter(Boolean).map((fact) => (
            <span key={fact}>{fact} </span>
          ))}
        </span>{" "}
        <span className="text-sm text-muted-foreground">Código {listing.code}</span>
      </Link>
    </li>
  );
}

export function Cards({ children }: { children: React.ReactNode }) {
  return <ul className="grid gap-x-6 gap-y-10 sm:grid-cols-2 lg:grid-cols-3">{children}</ul>;
}
