import { useEffect, useMemo, useRef, useState } from "react";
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
import type { Asked, Numbers } from "../api/use-dashboard";
import { useRemovePanel, useSavePanel, type Panel } from "../api/use-saved-panel";
import { engineCards } from "../calculation";
import { askedOf, cardOf, freeId, leavingWith, written, type Card, type Entry } from "../catalog";
import { nameOf } from "../texts";
import { CardForm, type Book } from "./card-form";
import { CardGallery } from "./card-gallery";
import { CardTools } from "./card-tools";
import { FormulaForm } from "./formula-form";
import { panelGrid, PanelCardBox } from "./panel-card";
import { useCardDrag } from "./use-card-drag";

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
  const lateFailure = useLateFailure(undefined, { name: "Painel" });
  const dirty = written(cards) !== written(start);
  // Only prepared: a formula is calculated in its own sheet, so that a heavy panel always opens to be changed.
  const { isRead, engine } = useMemo(() => {
    const read = new Set(asked.map((each) => JSON.stringify(each)));
    const isRead = (card: Card) => askedOf(card).some((now) => read.has(JSON.stringify(now)));
    return { isRead, engine: engineCards(cards, numbers, (card) => !isRead(card) || isReading) };
  }, [asked, cards, numbers, isReading]);
  useLeaveGuard(dirty, setExit);
  useEffect(() => focusOnMount(headingRef.current), []);

  const { drag, onPointerDown } = useCardDrag((id, over) => move(id, cards.findIndex((card) => card.id === over)));

  const focusCard = (id?: string) => () =>
    (listRef.current?.querySelector<HTMLElement>(`[data-card="${id}"]`) ?? headingRef.current)?.focus();

  function change(next: Card[], text: string) {
    if (isBusy) return;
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

  function add(entry: Entry) {
    // The book that the panel already uses: the person did not choose another one.
    const used = cards.map(({ filter }) => filter?.book_id).find((id) => books.some((book) => book.id === id));
    return put(cardOf(entry, freeId(cards), used ?? bookId));
  }

  function put(card: Card) {
    change([...cards, card], `${nameOf(card)} entrou no fim do painel.`);
    return focusCard(card.id);
  }

  async function save() {
    if (isBusy) return;
    // With a lost answer, what is saved may not be how it began.
    if (!dirty && lost.current.length === 0) return onEnd();
    // Not the callbacks of the mutation: they do not run on a page left behind.
    try {
      await saving.mutateAsync({ cards, base, lost: lost.current });
    } catch (error) {
      if (error instanceof Error && isUnconfirmed(error)) lost.current.push(written(cards));
      return void lateFailure(error);
    }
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
    toast.success("O painel pronto voltou.");
    onEnd();
  }

  return (
    <div className="space-y-4">
      <TermsChanged dirty={dirty} />
      <div className="sticky top-14 z-30 -mx-1 space-y-3 border-b bg-background px-1 py-3 large-text:static lg:top-0">
        <div className="flex flex-wrap items-center gap-2">
          <h2
            ref={headingRef}
            tabIndex={-1}
            className="flex-[1_1_100%] text-base font-semibold md:flex-1"
          >
            Editar painel
          </h2>
          <div inert={isBusy} className="flex flex-wrap items-center gap-2 inert:opacity-60">
            <CardGallery
              entries={entries}
              cards={cards}
              onAdd={add}
              formula={(done) => (
                <FormulaForm
                  start={{ id: freeId(cards), kind: "formula", title: "Minha conta", width: 1, height: 1 }}
                  isNew
                  cards={cards}
                  engine={engine}
                  isReading={isReading}
                  submitLabel="Pôr no painel"
                  onApply={(card) => done(put(card))}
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
      <div ref={listRef} inert={isBusy} className={cn(panelGrid, "inert:opacity-60")}>
        {cards.map((card, place) => {
          const isKnown = isRead(card);
          return (
            <PanelCardBox
              key={card.id}
              card={card}
              books={books}
              numbers={isKnown ? numbers?.find(({ id }) => id === card.id) : undefined}
              isReading={isKnown && isReading}
              lifted={drag?.id === card.id}
              target={drag !== null && drag.over === card.id && drag.id !== card.id}
              tools={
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
                      <FormulaForm start={card} isNew={false} cards={cards} engine={engine} isReading={isReading} submitLabel="Aplicar" onApply={apply} />
                    ) : (
                      <CardForm start={card} books={books} onApply={apply} />
                    );
                  }}
                  headingRef={headingRef}
                  onPointerDown={(event) => onPointerDown(event, card.id)}
                  onMove={(to, button) => {
                    move(card.id, to);
                    // The browser takes the focus from what changes place in the page.
                    afterRedraw(() => button.focus());
                  }}
                  onRemove={() => remove(card)}
                />
              }
            >
              {card.kind === "formula" ? (
                <code className="text-sm wrap-anywhere">{toTyped(card.text ?? "", engine)}</code>
              ) : (
                card.kind === "numbers" && !isKnown && <p className="text-sm text-muted-foreground">O número aparece quando você tocar em Pronto.</p>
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
