"use client";

import Link from "next/link";
import { useId, useRef, useState } from "react";
import { businessDate } from "@/components/shared/business-date";
import { focusNext, rowAfter } from "@/components/shared/focus-next";
import { Money } from "@/components/shared/money-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import type { Listing } from "../api/use-my-site";
import { HighlightsFailure, type HighlightOrder } from "./highlights";
import { siteLink } from "./site-address";
import { endingSoon, reasonsOf, statusOf, type Reason } from "./words";

const action = "h-auto min-h-11 justify-start whitespace-normal aria-disabled:opacity-50 md:min-h-9";

export function ListingRow({
  listing,
  siteAddress,
  order,
  headingRef,
  onCheck,
  onRemove,
}: {
  listing: Listing;
  // Only with the site on.
  siteAddress: string | null | undefined;
  order: HighlightOrder;
  headingRef: React.RefObject<HTMLElement | null>;
  onCheck: (opener: HTMLElement) => void;
  onRemove: () => Promise<boolean>;
}) {
  const id = useId();
  const rowRef = useRef<HTMLLIElement>(null);
  const [isOpen, setOpen] = useState(false);
  const [isRemoving, setRemoving] = useState(false);
  const { code, has_changed_text, is_shown, new_photos, property_id, title } = listing;
  const isHighlighted = order.has(property_id);

  async function remove() {
    if (isRemoving) return;
    const row = rowRef.current;
    const next = row && rowAfter(row);
    setRemoving(true);
    const isOut = await onRemove();
    setRemoving(false);
    if (isOut) focusNext(row, next ?? headingRef.current);
  }

  const check = (label: string) => (
    <Button variant="outline" className={action} onClick={(event) => onCheck(event.currentTarget)}>
      {label}{" "}
      <span className="sr-only">{code}</span>
    </Button>
  );

  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 py-4 text-sm">
      <div className="flex items-start gap-3">
        <Cover listing={listing} />
        <div className="min-w-0 flex-1 space-y-1">
          <p className="font-semibold wrap-anywhere">{title}</p>
          <p className="text-muted-foreground tabular-nums">{code}</p>
          <Prices listing={listing} />
          <StatusBadge status={statusOf(listing)} />
        </div>
      </div>
      <Reasons listing={listing} onCheck={onCheck} />
      {endingSoon(listing, businessDate(), businessDate(7)).map((text) => (
        <p key={text}>{text}</p>
      ))}
      {has_changed_text && (
        <div className="flex flex-wrap items-center gap-2">
          <p>O texto do imóvel mudou depois que você conferiu o do site.</p>
          {check("Ver a diferença")}
        </div>
      )}
      {new_photos > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          <p>{new_photos === 1 ? "1 foto nova não está no site." : `${new_photos} fotos novas não estão no site.`}</p>
          {check("Conferir")}
        </div>
      )}
      <Button
        variant="outline"
        className="h-11 md:h-9"
        aria-expanded={isOpen}
        aria-controls={id}
        aria-label={`Mais ações de ${code}`}
        onClick={() => setOpen(!isOpen)}
      >
        Mais ações
      </Button>
      {/* Only hidden: the focus comes back to what opened the sheet. */}
      <div id={id} hidden={!isOpen} className="flex flex-wrap gap-2">
        {check("Conferir textos e fotos")}
        {!order.hasFailed && (isHighlighted || !order.isFull) && (
          <Button
            variant="outline"
            className={action}
            aria-disabled={!order.isReady}
            onClick={() => {
              if (order.isReady) void (isHighlighted ? order.drop(property_id) : order.add(property_id));
            }}
          >
            {isHighlighted ? "Tirar do destaque" : "Pôr em destaque"}{" "}
            <span className="sr-only">{code}</span>
          </Button>
        )}
        {is_shown && siteAddress && (
          <Button asChild variant="outline" className={action}>
            {/* Only the code at the end finds the property. */}
            <a href={`${siteLink(siteAddress)}/imoveis/${code.toLowerCase()}`} target="_blank" rel="noopener">
              Ver no site{" "}
              <span className="sr-only">{code} (abre em nova aba)</span>
            </a>
          </Button>
        )}
        <Button variant="outline" className={action} aria-disabled={isRemoving} onClick={() => void remove()}>
          {isRemoving ? "Tirando…" : "Tirar do site"}{" "}
          <span className="sr-only">{code}</span>
        </Button>
        <HighlightsFailure order={order} placeRef={rowRef} />
        {!order.hasFailed && !isHighlighted && order.isFull && <p className="w-full">Você já tem 6 em destaque. Tire um antes.</p>}
      </div>
    </li>
  );
}

export function Cover({ listing: { cover } }: { listing: Listing }) {
  const [smallest] = cover;
  if (!smallest) return null;
  // The browser asks the storage directly: the image cache of Next would keep a copy.
  // eslint-disable-next-line @next/next/no-img-element
  return <img src={smallest.url} alt="" loading="lazy" className="h-15 w-20 shrink-0 rounded-md object-cover" />;
}

export function Prices({ listing: { purposes } }: { listing: Listing }) {
  return purposes.map(
    ({ price_cents, purpose }) =>
      typeof price_cents === "number" && (
        <p key={purpose}>
          {purpose === "sale" ? "Venda" : "Aluguel"} <Money cents={price_cents} />
          {purpose === "rent" && " por mês"}
        </p>
      ),
  );
}

function Reasons({ listing, onCheck }: { listing: Listing; onCheck: (opener: HTMLElement) => void }) {
  const id = useId();
  const [isOpen, setOpen] = useState(false);
  const { code } = listing;
  const [first, ...others] = reasonsOf(listing);
  if (!first) return null;
  return (
    <div className="space-y-2">
      <Solution reason={first} listing={listing} onCheck={onCheck} />
      {others.length > 0 && (
        <>
          <Button variant="ghost" className="h-11 px-0 underline md:h-9" aria-expanded={isOpen} aria-controls={id} onClick={() => setOpen(!isOpen)}>
            e mais {others.length}{" "}
            <span className="sr-only">
              {others.length === 1 ? "motivo" : "motivos"} de {code}
            </span>
          </Button>
          <div id={id} hidden={!isOpen} className="space-y-2">
            {others.map((reason) => (
              <Solution key={reason.text} reason={reason} listing={listing} onCheck={onCheck} />
            ))}
          </div>
        </>
      )}
    </div>
  );
}

function Solution({
  reason: { text, way },
  listing: { code, property_id },
  onCheck,
}: {
  reason: Reason;
  listing: Listing;
  onCheck: (opener: HTMLElement) => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
      <p className="min-w-0 wrap-anywhere">{text}</p>
      {way ? (
        <Button asChild variant="outline" className={action}>
          <Link href={`/imoveis/${property_id}${way.hash}`}>
            {way.label}{" "}
            <span className="sr-only">de {code}</span>
          </Link>
        </Button>
      ) : (
        <Button variant="outline" className={action} onClick={(event) => onCheck(event.currentTarget)}>
          Conferir{" "}
          <span className="sr-only">{code}</span>
        </Button>
      )}
    </div>
  );
}
