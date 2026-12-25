import { useState } from "react";
import { ArrowLeft, ArrowRight, GripVertical, SlidersHorizontal, X } from "lucide-react";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import type { Card } from "../catalog";
import { nameOf } from "../texts";
import { CardForm, type Book } from "./card-form";

const square = "size-11 aria-disabled:opacity-50 md:size-9";

export function CardTools({
  card,
  place,
  count,
  leaving,
  books,
  headingRef,
  onPointerDown,
  onMove,
  onApply,
  onRemove,
}: {
  card: Card;
  place: number;
  count: number;
  // The formulas that calculate with this card, which leave with it.
  leaving: Card[];
  books: Book[];
  headingRef: React.RefObject<HTMLElement | null>;
  onPointerDown: (event: React.PointerEvent) => void;
  onMove: (to: number, button: HTMLElement) => void;
  onApply: (card: Card) => void;
  onRemove: () => void;
}) {
  const [open, setOpen] = useState(false);
  const name = nameOf(card);
  const remove = (onClick?: () => void) => (
    <Button variant="ghost" size="icon" className={square} aria-label={`Tirar ${name}`} title="Tirar do painel" onClick={onClick}>
      <X aria-hidden />
    </Button>
  );
  const move = (to: number, label: string, Icon: typeof ArrowLeft) => {
    const isPossible = to >= 0 && to < count;
    return (
      <Button
        variant="ghost"
        size="icon"
        className={square}
        aria-label={`Mover ${name} para ${label}`}
        title={`Mover para ${label}`}
        aria-disabled={!isPossible}
        onClick={(event) => isPossible && onMove(to, event.currentTarget)}
      >
        <Icon aria-hidden className="max-md:rotate-90" />
      </Button>
    );
  };
  return (
    <div className="-mx-2 -mt-2 flex flex-wrap items-center">
      {/* For the finger and the mouse: the two buttons beside it do the same for everyone. */}
      <span
        aria-hidden
        title="Arraste para mover"
        className="flex size-11 cursor-grab touch-none items-center justify-center text-muted-foreground select-none md:size-9"
        onPointerDown={onPointerDown}
      >
        <GripVertical className="size-4" />
      </span>
      {move(place - 1, "antes", ArrowLeft)}
      {move(place + 1, "depois", ArrowRight)}
      <span className="flex-1" />
      {card.kind !== "unknown" && (
        <FormSheet
          title="Ajustar cartão"
          open={open}
          onOpenChange={setOpen}
          trigger={
            <Button variant="ghost" size="icon" className={square} aria-label={`Ajustar ${name}`} title="Gráfico, período e tamanho">
              <SlidersHorizontal aria-hidden />
            </Button>
          }
        >
          <CardForm
            start={card}
            books={books}
            onApply={(changed) => {
              onApply(changed);
              setOpen(false);
            }}
          />
        </FormSheet>
      )}
      {leaving.length === 0 ? (
        remove(onRemove)
      ) : (
        <ConfirmDialog
          trigger={remove()}
          title={`Tirar “${name}”?`}
          description={
            leaving.length === 1
              ? `“${nameOf(leaving[0])}” faz a conta com este cartão e sai junto.`
              : `Estes cartões fazem a conta com ele e saem junto: ${leaving.map(nameOf).join(", ")}.`
          }
          confirmLabel="Tirar todos"
          onConfirm={onRemove}
          headingRef={headingRef}
        />
      )}
    </div>
  );
}
