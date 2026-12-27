"use client";

import { Check } from "lucide-react";
import { TagField } from "@/components/shared/tag-field";
import { isListed, tagProblem } from "@/components/shared/tags";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { lettersOf } from "@/lib/states";

const common = [
  "Venda",
  "Locação",
  "Lançamentos",
  "Alto padrão",
  "Primeiro imóvel",
  "Minha Casa Minha Vida",
  "Imóveis usados",
  "Casas em condomínio",
  "Terrenos e lotes",
  "Imóveis comerciais",
  "Imóveis rurais",
  "Investimento",
];

const isSame = (one: string, other: string) => lettersOf(one) === lettersOf(other);
const commonOf = (text: string) => common.find((name) => isSame(name, text));

type Props = Omit<React.ComponentProps<typeof TagField>, "label" | "help" | "format" | "problemOf" | "suggestions">;

/** The common ones are a touch away, and any other is written. The form has all of them in one list. */
export function SpecialtiesField({ value, onChange, onBlur, ...props }: Props) {
  const { items, draft } = value;
  const isFull = items.length >= 50;
  const chosen = items.filter(commonOf);

  return (
    <FieldSet className="gap-4">
      <FieldLegend variant="label" className="mb-0">
        Especialidades
      </FieldLegend>
      <div className="flex flex-wrap gap-2">
        {common.map((name) => {
          const isChosen = chosen.some((item) => isSame(item, name));
          return (
            <Button
              key={name}
              type="button"
              variant={isChosen ? "secondary" : "outline"}
              className="h-auto min-h-11 whitespace-normal md:min-h-9"
              aria-pressed={isChosen}
              disabled={isFull && !isChosen}
              onClick={() =>
                onChange({ items: isChosen ? items.filter((item) => !isSame(item, name)) : [...items, name], draft })
              }
            >
              {isChosen && <Check aria-hidden />}
              {name}
            </Button>
          );
        })}
      </div>
      <TagField
        {...props}
        label="Outra especialidade (opcional)"
        value={{ items: items.filter((item) => !commonOf(item)), draft }}
        onChange={(own) =>
          onChange({
            items: [
              ...items.filter((item) => commonOf(item) || own.items.includes(item)),
              ...own.items.filter((item) => !items.includes(item)),
            ],
            draft: own.draft,
          })
        }
        onBlur={() => {
          onBlur();
          // What was typed and not added is saved too.
          const typed = commonOf(draft);
          if (typed && typed !== draft) onChange({ items, draft: typed });
        }}
        // One of the common ones that is typed goes to its button.
        format={(text) => commonOf(text) ?? text}
        problemOf={(own) => {
          const all = { items, draft: own.draft };
          return isListed(all) ? `${own.draft} já está na lista.` : tagProblem(all);
        }}
      />
    </FieldSet>
  );
}
