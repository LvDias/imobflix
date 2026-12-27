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
  size?: CardSize;
};

// "large" takes the place of four from `lg`, and "row" is one line of a list.
export type CardSize = "usual" | "large" | "row";

const cardSizes: Record<CardSize, { item?: string; link: string; frame: string; photo: string; sizes: string; upTo: number }> = {
  usual: {
    link: "flex-col",
    frame: "mb-3.5",
    photo: "aspect-4/3 w-full",
    sizes: "(min-width: 1024px) 24rem, (min-width: 640px) 50vw, 100vw",
    upTo: 640,
  },
  large: {
    item: "sm:col-span-2 lg:row-span-2",
    link: "flex-col",
    // As high as the two at its side.
    frame: "mb-3.5 aspect-4/3 lg:flex-1",
    photo: "absolute inset-0 size-full",
    sizes: "(min-width: 1024px) 50rem, 100vw",
    upTo: 1920,
  },
  row: {
    link: "gap-x-4 gap-y-3.5 sm:gap-x-6 large-text:flex-col",
    // Not narrower than "Reservado".
    frame: "w-2/5 min-w-32 shrink-0 self-start large-text:w-full",
    photo: "aspect-4/3 w-full",
    sizes: "(min-width: 1024px) 16rem, 40vw",
    upTo: 640,
  },
};

export function PropertyCard({ listing, links, purpose, isFirst, size = "usual" }: PropertyCardProps) {
  const { sale, rent } = listing;
  const { area, bedrooms, parking } = mainNumbers(listing);
  const showsSale = sale && purpose !== "rent";
  const showsRent = rent && purpose !== "sale";
  const look = cardSizes[size];
  return (
    <li className={cn("min-w-0", look.item)}>
      <Link href={links.listing(listing.slug)} prefetch={false} className={cn("group flex h-full", look.link)}>
        <span className={cn("relative block overflow-hidden bg-muted", look.frame)}>
          <SitePhoto
            images={listing.cover.images}
            alt=""
            upTo={look.upTo}
            sizes={look.sizes}
            isFirst={isFirst}
            className={look.photo}
          />
          {listing.is_reserved && <ReservedBadge className="absolute bottom-0 left-0" />}
        </span>{" "}
        <span className={cn("flex min-w-0 flex-col", size === "row" && "flex-1")}>
        <span className="grid gap-1">
          {showsSale && <Price purpose="sale" cents={sale.price_cents} label={purpose ? undefined : "Venda:"} />}{" "}
          {showsRent && <Price purpose="rent" cents={rent.rent_cents} label={purpose ? undefined : "Aluguel:"} />}{" "}
          {purpose && sale && rent && (
            <span className="text-sm">{purpose === "sale" ? "Também para alugar" : "Também à venda"}</span>
          )}
        </span>{" "}
        <span
          className={cn(
            "mt-1 font-semibold decoration-(--site-accent) decoration-2 underline-offset-[0.2em] group-hover:underline",
            size !== "row" && "line-clamp-2",
          )}
        >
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
        </span>
      </Link>
    </li>
  );
}

export function Cards({ inList = false, children }: { inList?: boolean; children: React.ReactNode }) {
  return <ul className={cn("grid gap-x-6", inList ? "gap-y-8 lg:grid-cols-2" : "gap-y-10 sm:grid-cols-2 lg:grid-cols-3")}>{children}</ul>;
}
