import { useRef, useState } from "react";
import { Plus, SquareFunction } from "lucide-react";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { MAX_FORMULAS } from "@/lib/formula/panel";
import { entryOf, type Card, type Entry } from "../catalog";
import type { Point } from "./hold-card";

export const maxNumbers = 24;
const hasMouse = () => window.matchMedia("(min-width: 768px) and (hover: hover) and (pointer: fine)").matches;

export function CardGallery({
  entries,
  cards,
  formula,
  onAdd,
  onCarry,
}: {
  entries: Entry[];
  cards: Card[];
  // `done` closes the sheet, and says who gets the focus then.
  formula: (done: (landing: () => void) => void) => React.ReactNode;
  onAdd: (entry: Entry) => () => void;
  // With the mouse the card is born under it, and the person puts it where they want.
  onCarry: (entry: Entry, from: Point, by: "loose" | "pressed") => () => void;
}) {
  const [isFormula, setFormula] = useState(false);
  const [open, setOpen] = useState(false);
  // Who gets the focus after it closes.
  const [landing, setLanding] = useState<{ land: () => void }>();
  const areas = [...new Set(entries.map(({ area }) => area))];
  const there = new Set(cards.map(entryOf));
  const formulas = cards.filter(({ kind }) => kind === "formula").length;
  const isFull = cards.length - formulas >= maxNumbers;
  const pull = useRef<Point & { entry: Entry }>(undefined);
  const close = (land: () => void) => {
    setLanding({ land });
    setOpen(false);
  };
  function onPointerMove({ clientX: x, clientY: y, buttons }: React.PointerEvent) {
    const from = pull.current;
    if (!from || Math.hypot(x - from.x, y - from.y) < 8) return;
    pull.current = undefined;
    if (buttons === 1) close(onCarry(from.entry, { x, y }, "pressed"));
  }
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
          <Button variant="outline" className="h-auto min-h-11 w-full justify-start gap-3 py-2 text-left whitespace-normal" onClick={() => setFormula(true)}>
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
          <ul className="divide-y" onPointerMove={onPointerMove} onPointerUp={() => (pull.current = undefined)}>
            {entries
              .filter((entry) => entry.area === area)
              .map((entry) => (
                <li
                  key={entry.title}
                  onPointerDown={(event) => {
                    // The button has its click: a hand that slips on it would bring two cards.
                    const isButton = event.target instanceof Element && event.target.closest("button");
                    if (!isButton && hasMouse() && event.button === 0) pull.current = { entry, x: event.clientX, y: event.clientY };
                  }}
                  className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-3 md:cursor-grab md:select-none"
                >
                  <div className="min-w-0 flex-[1_1_12rem] text-sm">
                    <p className="wrap-anywhere">{entry.title}</p>
                    <p className="text-muted-foreground">
                      {entry.about}
                      {there.has(entry) && " Já está no painel."}
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    className="h-11 md:h-9"
                    onClick={(event) =>
                      // A click of the keyboard has no place on the screen.
                      close(event.detail > 0 && hasMouse() ? onCarry(entry, { x: event.clientX, y: event.clientY }, "loose") : onAdd(entry))
                    }
                  >
                    Pôr<span className="sr-only">: {entry.title}</span>
                  </Button>
                </li>
              ))}
          </ul>
        </section>
      ))}
    </FormSheet>
  );
}
