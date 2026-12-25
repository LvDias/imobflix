import { useState } from "react";
import { Plus, SquareFunction } from "lucide-react";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { MAX_FORMULAS } from "@/lib/formula/panel";
import { entryOf, type Card, type Entry } from "../catalog";

export const maxNumbers = 24;

export function CardGallery({
  entries,
  cards,
  formula,
  onAdd,
}: {
  entries: Entry[];
  cards: Card[];
  // `done` closes the sheet, and says who gets the focus then.
  formula: (done: (landing: () => void) => void) => React.ReactNode;
  onAdd: (entry: Entry) => () => void;
}) {
  const [isFormula, setFormula] = useState(false);
  const [open, setOpen] = useState(false);
  // Who gets the focus after it closes.
  const [landing, setLanding] = useState<{ land: () => void }>();
  const areas = [...new Set(entries.map(({ area }) => area))];
  const there = new Set(cards.map(entryOf));
  const formulas = cards.filter(({ kind }) => kind === "formula").length;
  const isFull = cards.length - formulas >= maxNumbers;
  const close = (land: () => void) => {
    setLanding({ land });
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
          <ul className="divide-y">
            {entries
              .filter((entry) => entry.area === area)
              .map((entry) => (
                <li key={entry.title} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-3">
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
                    onClick={() => close(onAdd(entry))}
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
