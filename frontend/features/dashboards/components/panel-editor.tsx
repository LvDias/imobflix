import { useEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useRouter } from "next/navigation";
import { LayoutDashboard } from "lucide-react";
import { toast } from "sonner";
import { cn } from "cn";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { LeaveDialog, useLeaveGuard } from "@/components/shared/leave-dialog";
import { SaveFailure } from "@/components/shared/save-failure";
import { TermsChanged } from "@/components/shared/terms-watch";
import { Button } from "@/components/ui/button";
import { toTyped } from "@/lib/formula/panel";
import { useCreditCards, type Asked, type Numbers } from "../api/use-dashboard";
import { useRemovePanel, useSavePanel, type Panel } from "../api/use-saved-panel";
import { engineCards } from "../calculation";
import { columns, tallest } from "../arrange";
import { askedOf, cardOf, freeId, leavingWith, written, type Card, type Entry, type Offer } from "../catalog";
import { nameOf } from "../texts";
import { CardForm, type Book } from "./card-form";
import { CardGallery } from "./card-gallery";
import { CardTools } from "./card-tools";
import { FormulaForm } from "./formula-form";
import { edges, holdCard, type Edge, type Point } from "./hold-card";
import { panelGrid, PanelCardBox } from "./panel-card";

const hints = {
  none: "Arraste o cartão para mover. Puxe qualquer borda para mudar o tamanho.",
  loose: "Clique onde quer pôr, ou aperte e puxe para já dar o tamanho. Esc desiste.",
  pressed: "Solte onde quer pôr. Esc desiste.",
};

// Over the border, half out of the card. On a phone there is only the bottom, and only its middle: a finger beside it scrolls the page.
const edgeClasses: Record<Edge, string> = {
  n: "inset-x-3 -top-2 h-4 cursor-ns-resize max-md:hidden",
  s: "inset-x-3 -bottom-2 h-4 cursor-ns-resize max-md:inset-x-auto max-md:-bottom-4 max-md:left-1/2 max-md:h-11 max-md:w-24 max-md:-translate-x-1/2",
  e: "inset-y-3 -right-2 w-4 cursor-ew-resize max-md:hidden",
  w: "inset-y-3 -left-2 w-4 cursor-ew-resize max-md:hidden",
  ne: "-top-2 -right-2 size-5 cursor-nesw-resize max-md:hidden",
  nw: "-top-2 -left-2 size-5 cursor-nwse-resize max-md:hidden",
  se: "-right-2 -bottom-2 size-6 cursor-nwse-resize max-md:hidden",
  sw: "-bottom-2 -left-2 size-6 cursor-nesw-resize max-md:hidden",
};

export function PanelEditor({
  start: startNow,
  base: baseNow,
  entries,
  books,
  bookId,
  asked,
  numbers,
  isReading,
  onReload,
  onEnd,
}: {
  start: Card[];
  base: Panel | null;
  entries: Entry[];
  books: Book[];
  bookId?: string;
  // What the numbers answer: a card that asks something else has none until the panel is saved.
  asked: Asked[];
  numbers?: Numbers[];
  isReading: boolean;
  onReload: () => Promise<unknown>;
  onEnd: () => void;
}) {
  const router = useRouter();
  // As they were when the editing began: read again meanwhile, a newer version would be written over without a word.
  const [{ start, base }] = useState({ start: startNow, base: baseNow });
  const [cards, setCards] = useState(start);
  const [said, setSaid] = useState("");
  const [asking, setAsking] = useState(false);
  const [exit, setExit] = useState<string>();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const afterRedraw = useAfterRedraw();
  const saving = useSavePanel();
  const removing = useRemovePanel();
  // While it is sent, a change would be lost without a word, and "Cancelar" would not be true.
  const isBusy = saving.isPending || removing.isPending;
  const lost = useRef<string[]>([]);
  const lateFailure = useLateFailure(undefined, { name: "Painel", recordId: "panel" });
  const dirty = written(cards) !== written(start);
  // Only prepared: a formula is calculated in its own sheet, so that a heavy panel always opens to be changed.
  const { isRead, engine } = useMemo(() => {
    const read = new Set(asked.map((each) => JSON.stringify(each)));
    const isRead = (card: Card) => askedOf(card).some((now) => read.has(JSON.stringify(now)));
    return { isRead, engine: engineCards(cards, numbers, (card) => !isRead(card) || isReading) };
  }, [asked, cards, numbers, isReading]);
  // The book that the panel already uses: the person did not choose another one.
  const bookInUse = cards.map(({ filter }) => filter?.book_id).find((id) => books.some((book) => book.id === id)) ?? bookId;
  const creditCards = useCreditCards(entries.some(({ source }) => source === "credit_card") ? bookInUse : undefined);
  // Two of these have the same title: what tells them apart is this name.
  const creditNameOf = (card?: Card) =>
    card?.source === "credit_card"
      ? (creditCards.data?.find(({ id }) => id === card.filter?.card_id)?.name ?? (isRead(card) ? numbers?.find(({ id }) => id === card.id)?.credit_card?.name : undefined))
      : undefined;
  useLeaveGuard(dirty, setExit);
  useEffect(() => focusOnMount(headingRef.current), []);

  // Ends the gesture that is going on, if there is one.
  const giveUp = useRef<ReturnType<typeof holdCard>>(undefined);
  const [carrying, setCarrying] = useState<"loose" | "pressed">();
  useEffect(() => () => giveUp.current?.(true), []);

  function hold(held: Card[], card: Card, from: Point, how: { edge?: Edge; pointerId?: number; carried?: "loose" | "pressed" }) {
    giveUp.current?.();
    const grid = listRef.current;
    if (!grid || isBusy) return;
    giveUp.current = holdCard({
      grid,
      cards: held,
      id: card.id,
      from,
      ...how,
      end: (dropped) => {
        giveUp.current = undefined;
        // The cards slide from where they were to where this drawing puts them.
        flushSync(() => {
          setCarrying(undefined);
          if (!dropped) {
            if (!how.carried) return;
            setCards((now) => now.filter(({ id }) => id !== card.id));
            return setSaid(`${nameOf(card)} não entrou.`);
          }
          const { order, size } = dropped;
          const isResized = size.width !== card.width || size.height !== card.height;
          if (!how.carried && !isResized && order.every((id, index) => held[index].id === id)) return;
          const next = order.flatMap((id) => held.find((each) => each.id === id) ?? []).map((each) => (each.id === card.id ? { ...each, ...size } : each));
          const place = `posição ${order.indexOf(card.id) + 1} de ${order.length}`;
          change(next, `${nameOf(card)}: ${place}${isResized ? `, largura ${size.width} de ${columns}, altura ${size.height} de ${tallest}` : ""}.`);
        });
        if (!how.carried) return;
        const landed = dropped ? cardBox(card.id) : undefined;
        (landed ?? headingRef.current)?.focus({ preventScroll: true });
        // Nearest to the hand may still be below what is on the screen.
        landed?.scrollIntoView?.({ block: "nearest" });
      },
    });
  }

  function onPointerDown(event: React.PointerEvent<HTMLElement>, card: Card) {
    const target = event.target as Element;
    // The sheet of a card is of the card for React, and not in the page.
    if (event.button !== 0 || !event.isPrimary || !event.currentTarget.contains(target)) return;
    const edge = target.closest<HTMLElement>("[data-edge]")?.dataset.edge as Edge | undefined;
    if (!edge && target.closest("a, button, [role=group]")) return;
    // A finger on the card scrolls the page.
    if (!edge && event.pointerType !== "mouse" && !target.closest("[data-grip]")) return;
    hold(cards, card, { x: event.clientX, y: event.clientY }, { edge, pointerId: event.pointerId });
  }

  const cardBox = (id?: string) => listRef.current?.querySelector<HTMLElement>(`[data-card="${id}"]`);
  const focusCard = (id?: string) => () => (cardBox(id) ?? headingRef.current)?.focus();

  function change(next: Card[], text: string) {
    if (isBusy) return;
    giveUp.current?.();
    setCards(next);
    setSaid(text);
    // What failed was another arrangement.
    saving.reset();
  }

  function move(id: string, to: number) {
    const card = cards.find((each) => each.id === id);
    if (!card || to < 0) return;
    const next = cards.filter((each) => each !== card);
    next.splice(to, 0, card);
    change(next, `${nameOf(card)}: posição ${to + 1} de ${cards.length}.`);
  }

  function remove(card: Card) {
    const leaving = leavingWith(cards, card.id);
    const after = cards.slice(cards.indexOf(card)).find((each) => !leaving.includes(each));
    change(
      cards.filter((each) => !leaving.includes(each)),
      leaving.length === 1 ? `${nameOf(card)} saiu do painel.` : `${leaving.length} cartões saíram do painel.`,
    );
    afterRedraw(focusCard(after?.id));
  }

  const newCard = (offer: Offer) => cardOf(offer, freeId(cards), bookInUse, offer.creditCard?.id);

  function carry(offer: Offer, from: Point, by: "loose" | "pressed") {
    const card = newCard(offer);
    const next = [...cards, card];
    flushSync(() => {
      change(next, `${nameOf(card)} está com o mouse. Clique onde quer pôr, ou Esc para desistir.`);
      setCarrying(by);
    });
    hold(next, card, from, { carried: by });
    // The sheet that closes gives the focus. If the card was already given up, the title has it.
    return () => (cardBox(card.id) ?? headingRef.current)?.focus({ preventScroll: true });
  }

  function put(card: Card) {
    change([...cards, card], `${nameOf(card)} entrou no fim do painel.`);
    return focusCard(card.id);
  }

  async function save() {
    // With a card in the hand, what is on the screen is not yet what would be sent.
    if (isBusy || giveUp.current) return;
    // With a lost answer, what is saved may not be how it began.
    if (!dirty && lost.current.length === 0) return onEnd();
    // Not the callbacks of the mutation: they do not run on a page left behind.
    try {
      await saving.mutateAsync({ cards, base, lost: lost.current });
    } catch (error) {
      if (error instanceof Error && isUnconfirmed(error)) lost.current.push(written(cards));
      return void lateFailure(error);
    }
    lateFailure.answered();
    toast.success("Painel salvo.");
    onEnd();
  }

  function leave() {
    onEnd();
    if (lost.current.length === 0) return;
    toast.warning("O último envio pode ter sido salvo.");
    // Failed, it leaves the panel as it was read before, and the notice already said what may have happened.
    onReload().catch(() => {});
  }

  async function goBack(id: string) {
    if (isBusy) return;
    try {
      await removing.mutateAsync(id);
    } catch (error) {
      return void lateFailure(error);
    }
    lateFailure.answered();
    toast.success("O painel pronto voltou.");
    onEnd();
  }

  return (
    <div className="space-y-4">
      <TermsChanged dirty={dirty} />
      <div className="sticky top-14 z-30 -mx-1 space-y-3 border-b bg-background px-1 py-3 large-text:static lg:top-0">
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex-[1_1_100%] md:flex-1">
            <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
              Editar painel
            </h2>
            {/* Always of two lines: another sentence in the middle of a gesture would push the cards. */}
            <p aria-hidden className="line-clamp-2 min-h-10 max-w-prose text-sm text-muted-foreground max-md:hidden">
              {hints[carrying ?? "none"]}
            </p>
          </div>
          <div inert={isBusy} className="flex flex-wrap items-center gap-2 inert:opacity-60">
            <CardGallery
              entries={entries}
              cards={cards}
              bookId={bookInUse}
              creditCards={creditCards}
              onAdd={(offer) => put(newCard(offer))}
              onCarry={carry}
              formula={(done) => (
                <FormulaForm
                  start={{ id: freeId(cards), kind: "formula", title: "Minha conta", width: 3, height: 4 }}
                  isNew
                  cards={cards}
                  engine={engine}
                  detailOf={(id) => creditNameOf(cards.find((each) => each.id === id))}
                  isReading={isReading}
                  submitLabel="Pôr no painel"
                  onApply={(card) => done(() => put(card))}
                />
              )}
            />
            <Button variant="outline" className="h-11 md:h-9" onClick={() => (dirty ? setAsking(true) : leave())}>
              Cancelar
            </Button>
          </div>
          <Button className="h-11 md:h-9" aria-disabled={saving.isPending} onClick={() => void save()}>
            {saving.isPending ? "Salvando…" : "Pronto"}
          </Button>
        </div>
        {saving.error && (
          <SaveFailure
            key={saving.submittedAt}
            error={saving.error}
            staleText="Nada foi salvo: este painel mudou em outro lugar."
            keepsTyped="Ao recarregar, as suas mudanças se perdem."
            unconfirmed={maybeDone(saving.error, "o painel foi salvo", "toque de novo em Pronto")}
            onReload={async () => {
              await onReload();
              onEnd();
            }}
          />
        )}
      </div>
      <p role="status" className="sr-only">
        {said}
      </p>
      {cards.length === 0 && (
        <EmptyState icon={LayoutDashboard} title="O painel está vazio." description="Toque em Pôr cartão para escolher o que ele mostra." />
      )}
      <div ref={listRef} inert={isBusy} className={cn(panelGrid, "data-held:*:pointer-events-none inert:opacity-60")}>
        {cards.map((card, place) => {
          const isKnown = isRead(card);
          return (
            <PanelCardBox
              key={card.id}
              card={card}
              books={books}
              numbers={isKnown ? numbers?.find(({ id }) => id === card.id) : undefined}
              isReading={isKnown && isReading}
              onPointerDown={(event) => onPointerDown(event, card)}
              tools={
                <>
                  {edges.map((edge) => (
                    <span key={edge} aria-hidden data-edge={edge} className={cn("absolute touch-none", edgeClasses[edge])} />
                  ))}
                  {/* Where the hand may pull: a line on a phone, a corner on a computer. */}
                  <span
                    aria-hidden
                    className="pointer-events-none absolute bottom-1 left-1/2 h-1 w-10 -translate-x-1/2 rounded-full bg-input md:right-1.5 md:bottom-1.5 md:left-auto md:size-2.5 md:translate-x-0 md:rounded-none md:rounded-br-md md:border-r-2 md:border-b-2 md:border-input md:bg-transparent"
                  />
                  <CardTools
                    card={card}
                    place={place}
                    count={cards.length}
                    leaving={leavingWith(cards, card.id).filter((each) => each !== card)}
                    form={(close) => {
                      const apply = (changed: Card) => {
                        change(cards.map((each) => (each === card ? changed : each)), `${nameOf(changed)} mudou.`);
                        close();
                      };
                      return card.kind === "formula" ? (
                        <FormulaForm start={card} isNew={false} cards={cards} engine={engine} detailOf={(id) => creditNameOf(cards.find((each) => each.id === id))} isReading={isReading} submitLabel="Aplicar" onApply={apply} />
                      ) : (
                        <CardForm start={card} books={books} onApply={apply} />
                      );
                    }}
                    headingRef={headingRef}
                    onMove={(to, button) => {
                      move(card.id, to);
                      // The browser takes the focus from what changes place in the page.
                      afterRedraw(() => button.focus());
                    }}
                    onRemove={() => remove(card)}
                  />
                </>
              }
            >
              {card.kind === "formula" ? (
                <code className="line-clamp-2 text-sm wrap-anywhere large-text:line-clamp-none">{toTyped(card.text ?? "", engine)}</code>
              ) : (
                card.kind === "numbers" &&
                !isKnown && (
                  <div className="text-sm">
                    {creditNameOf(card) && <p className="wrap-anywhere">{creditNameOf(card)}</p>}
                    <p className="text-muted-foreground">O número aparece quando você tocar em Pronto.</p>
                  </div>
                )
              )}
            </PanelCardBox>
          );
        })}
      </div>
      {base && (
        <div className="space-y-3 border-t pt-4">
          <ConfirmDialog
            trigger={
              <Button variant="outline" className="h-11 md:h-9" aria-disabled={removing.isPending}>
                {removing.isPending ? "Voltando…" : "Voltar ao painel pronto"}
              </Button>
            }
            title="Voltar ao painel pronto?"
            description="Os cartões e as fórmulas que você montou são apagados, e não dá para desfazer. Os números do Financeiro e dos negócios continuam como estão."
            confirmLabel="Apagar o meu e voltar"
            onConfirm={() => void goBack(base.id)}
            headingRef={headingRef}
          />
          {removing.error && (
            <SaveFailure
              key={removing.submittedAt}
              error={removing.error}
              unconfirmed={maybeDone(removing.error, "o painel pronto voltou", "toque de novo em Voltar ao painel pronto")}
            />
          )}
        </div>
      )}
      <LeaveDialog
        open={asking || exit !== undefined}
        onStay={() => {
          setAsking(false);
          setExit(undefined);
        }}
        onLeave={() => {
          setAsking(false);
          setExit(undefined);
          leave();
          if (exit) router.push(exit);
        }}
        fallbackFocus={headingRef}
        title="Descartar as mudanças do painel?"
        description="O painel volta a ser como estava."
        leaveLabel="Descartar"
      />
    </div>
  );
}
