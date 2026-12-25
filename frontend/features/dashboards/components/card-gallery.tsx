import { useRef, useState } from "react";
import { Plus } from "lucide-react";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { entryOf, type Card, type Entry } from "../catalog";

export function CardGallery({ entries, cards, onAdd }: { entries: Entry[]; cards: Card[]; onAdd: (entry: Entry) => () => void }) {
  const [open, setOpen] = useState(false);
  const landing = useRef<() => void>(undefined);
  const areas = [...new Set(entries.map(({ area }) => area))];
  const there = new Set(cards.map(entryOf));
  return (
    <FormSheet
      title="Pôr cartão"
      open={open}
      startsAtTitle
      onOpenChange={setOpen}
      onCloseAutoFocus={(event) => {
        if (!landing.current) return;
        event.preventDefault();
        landing.current();
        landing.current = undefined;
      }}
      trigger={
        <Button variant="outline" className="h-11 md:h-9">
          <Plus aria-hidden />
          Pôr cartão
        </Button>
      }
    >
      {areas.map((area) => (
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
                    onClick={() => {
                      landing.current = onAdd(entry);
                      setOpen(false);
                    }}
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
