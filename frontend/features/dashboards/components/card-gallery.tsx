import { useRef, useState } from "react";
import Link from "next/link";
import { Plus, SquareFunction } from "lucide-react";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { MAX_FORMULAS } from "@/lib/formula/panel";
import type { useCreditCards } from "../api/use-dashboard";
import { entryOf, type Card, type Entry, type Offer } from "../catalog";
import { ChartExample } from "./chart-example";
import type { Point } from "./hold-card";

const nameOf = ({ title, creditCard }: Offer) => (creditCard ? `${title}: ${creditCard.name}` : title);
export const maxNumbers = 24;
const hasMouse = () => window.matchMedia("(min-width: 768px) and (hover: hover) and (pointer: fine)").matches;

export function CardGallery({
  entries,
  bookId,
  creditCards,
  cards,
  formula,
  onAdd,
  onCarry,
}: {
  entries: Entry[];
  // Of this book are the credit cards, and what is put.
  bookId?: string;
  creditCards: ReturnType<typeof useCreditCards>;
  cards: Card[];
  // `done` puts the card and closes the sheet. What it puts says who gets the focus then.
  formula: (done: (put: () => () => void) => void) => React.ReactNode;
  onAdd: (offer: Offer) => () => void;
  // With the mouse the card is born under it, and the person puts it where they want.
  onCarry: (offer: Offer, from: Point, by: "loose" | "pressed") => () => void;
}) {
  const [isFormula, setFormula] = useState(false);
  const [open, setOpen] = useState(false);
  // Who gets the focus after it closes.
  const [landing, setLanding] = useState<{ land: () => void }>();
  const areas = [...new Set(entries.map(({ area }) => area))];
  const offers = entries.flatMap((entry): Offer[] =>
    entry.source === "credit_card" ? (creditCards.data ?? []).map((creditCard) => ({ ...entry, creditCard })) : [entry],
  );
  const isThere = ({ title, creditCard }: Offer) =>
    cards.some((card) => entryOf(card)?.title === title && (!creditCard || card.filter?.card_id === creditCard.id));
  const formulas = cards.filter(({ kind }) => kind === "formula").length;
  const isFull = cards.length - formulas >= maxNumbers;
  const close = (put: () => () => void) => {
    // It stays on the screen while it leaves: a second press there would bring a second card.
    if (!open) return;
    setLanding({ land: put() });
    setOpen(false);
  };
  return (
    <FormSheet
      title={isFormula ? "Criar com fórmula" : "Pôr cartão"}
      open={open}
      startsAtTitle
      onOpenChange={(next) => {
        if (next) setFormula(false);
        setOpen(next);
      }}
      onCloseAutoFocus={(event) => {
        if (!landing) return;
        event.preventDefault();
        landing.land();
        setLanding(undefined);
      }}
      trigger={
        <Button variant="outline" className="h-11 md:h-9">
          <Plus aria-hidden />
          Pôr cartão
        </Button>
      }
    >
      {isFormula && formula(close)}
      {!isFormula &&
        (formulas < MAX_FORMULAS ? (
          <Button variant="outline" className="h-auto min-h-11 w-full justify-start gap-3 py-2 text-left whitespace-normal dark:hover:bg-input/40" onClick={() => setFormula(true)}>
            <SquareFunction aria-hidden />
            <span className="min-w-0">
              Criar com fórmula
              <span className="block text-xs font-normal text-muted-foreground">Faça contas com os cartões, como numa planilha.</span>
            </span>
          </Button>
        ) : (
          <p className="text-sm text-muted-foreground">O painel já tem {MAX_FORMULAS} fórmulas, que é o máximo.</p>
        ))}
      {!isFormula && isFull && <p className="text-sm text-muted-foreground">O painel já tem {maxNumbers} cartões de números, que é o máximo.</p>}
      {!isFormula && !isFull && areas.map((area) => (
        <section key={area} aria-label={area} className="space-y-1">
          <h3 className="text-sm font-semibold">{area}</h3>
          {area === "Cartão de crédito" && <NoCreditCard bookId={bookId} creditCards={creditCards} />}
          <Offers offers={offers.filter((offer) => offer.area === area)} isThere={isThere} onAdd={(offer) => close(() => onAdd(offer))} onCarry={(...how) => close(() => onCarry(...how))} />
        </section>
      ))}
    </FormSheet>
  );
}

function Offers({
  offers,
  isThere,
  onAdd,
  onCarry,
}: {
  offers: Offer[];
  isThere: (offer: Offer) => boolean;
  onAdd: (offer: Offer) => void;
  onCarry: (offer: Offer, from: Point, by: "loose" | "pressed") => void;
}) {
  const pull = useRef<Point & { offer: Offer }>(undefined);
  function onPointerDown(event: React.PointerEvent, offer: Offer) {
    // The button has its click: a hand that slips on it would bring two cards.
    const isButton = event.target instanceof Element && event.target.closest("button");
    if (!isButton && hasMouse() && event.button === 0) pull.current = { offer, x: event.clientX, y: event.clientY };
  }
  function onPointerUp() {
    pull.current = undefined;
  }
  function onPointerMove({ clientX: x, clientY: y, buttons }: React.PointerEvent) {
    const from = pull.current;
    if (!from || Math.hypot(x - from.x, y - from.y) < 8) return;
    pull.current = undefined;
    if (buttons === 1) onCarry(from.offer, { x, y }, "pressed");
  }
  if (offers.length === 0) return null;
  return (
    <ul className="divide-y" onPointerMove={onPointerMove} onPointerUp={onPointerUp}>
      {offers.map((offer) => (
        <li
          key={`${offer.title} ${offer.creditCard?.id}`}
          onPointerDown={(event) => onPointerDown(event, offer)}
          className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-3 md:cursor-grab md:select-none"
        >
          <div className="flex min-w-0 flex-[1_1_12rem] items-center gap-3 text-sm">
            <span className="w-14 shrink-0 large-text:hidden">
              <ChartExample chart={offer.chart} isByMonth={offer.shows === "month"} />
            </span>
            <div className="min-w-0">
              <p className="wrap-anywhere">{nameOf(offer)}</p>
              <p className="text-muted-foreground">
                {offer.about}
                {isThere(offer) && " Já está no painel."}
              </p>
            </div>
          </div>
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={(event) =>
              // A click of the keyboard has no place on the screen.
              event.detail > 0 && hasMouse() ? onCarry(offer, { x: event.clientX, y: event.clientY }, "loose") : onAdd(offer)
            }
          >
            Pôr<span className="sr-only">: {nameOf(offer)}</span>
          </Button>
        </li>
      ))}
    </ul>
  );
}

function NoCreditCard({ bookId = "", creditCards }: { bookId?: string; creditCards: ReturnType<typeof useCreditCards> }) {
  if (creditCards.data?.length) return null;
  const button = "h-11 md:h-9";
  return (
    <div className="space-y-2 py-2 text-sm">
      <p role="status" className="text-muted-foreground">
        {creditCards.data ? "Nenhum cartão neste livro." : creditCards.isFetching ? "Carregando…" : "Não foi possível carregar os cartões."}
      </p>
      {creditCards.data ? (
        <Button asChild variant="outline" className={button}>
          <Link href={`/financeiro/ajustes?${new URLSearchParams({ livro: bookId, secao: "cartoes" })}`}>Cadastrar cartão</Link>
        </Button>
      ) : (
        !creditCards.isFetching && (
          <Button variant="outline" className={button} onClick={() => void creditCards.refetch()}>
            Tentar novamente
          </Button>
        )
      )}
    </div>
  );
}
