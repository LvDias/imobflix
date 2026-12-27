"use client";

import { X } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Combobox, type ComboboxOption } from "./combobox";
import { focusField } from "./focus-field";
import { FormField } from "./form-field";
import { allTags, isListed, tagProblem, toTags, type Tags } from "./tags";

export function TagField({
  label,
  help,
  error,
  format = (text) => text,
  problemOf = tagProblem,
  suggestions,
  name,
  value,
  onChange,
  onBlur,
  onFocus,
  ref,
}: {
  label: string;
  help?: string;
  error?: string;
  format?: (text: string) => string;
  problemOf?: (tags: Tags) => string | undefined;
  /** What may be meant by the draft: the one chosen is added by its name. Any other text is still accepted. */
  suggestions?: ComboboxOption[];
  name: string;
  value: Tags;
  onChange: (tags: Tags) => void;
  onBlur: () => void;
  onFocus?: () => void;
  ref: React.Ref<HTMLInputElement>;
}) {
  const [refused, setRefused] = useState<string>();
  const [news, setNews] = useState("");

  function add(text = value.draft) {
    const tag = format(text.trim());
    if (!tag) return;
    const tags = { ...value, draft: tag };
    const problem = isListed(tags) ? `${tag} já está na lista.` : problemOf(tags);
    setRefused(problem);
    if (problem) return;
    onChange(toTags(allTags(tags)));
    setNews(`${tag}: item adicionado.`);
  }

  function type(draft: string) {
    setRefused(undefined);
    onChange({ ...value, draft });
  }

  return (
    <div className="space-y-2">
      <FormField label={label} help={help} error={refused ?? error}>
        {(control) => (
          <div className="flex gap-2 large-text:flex-wrap">
            {/* Enter in the open list chooses, and only then stops here. */}
            <div
              className="min-w-0 flex-1 large-text:basis-full"
              onKeyDown={(event) => {
                if (event.key !== "Enter" || event.nativeEvent.isComposing || event.defaultPrevented) return;
                event.preventDefault();
                add();
              }}
            >
              {suggestions ? (
                <Combobox
                  {...control}
                  ref={ref}
                  name={name}
                  value={value.draft}
                  options={suggestions}
                  onFocus={onFocus}
                  onBlur={onBlur}
                  onType={type}
                  onPick={(option) => add(option.name)}
                />
              ) : (
                <Input
                  {...control}
                  ref={ref}
                  name={name}
                  value={value.draft}
                  autoComplete="off"
                  onFocus={onFocus}
                  onBlur={onBlur}
                  onChange={(event) => type(event.target.value)}
                />
              )}
            </div>
            <Button variant="outline" type="button" className="h-11 md:h-9" onClick={() => add()}>
              Adicionar{" "}<span className="sr-only">em {label}</span>
            </Button>
          </div>
        )}
      </FormField>
      {value.items.length > 0 && (
        <ul aria-label={label} className="flex flex-wrap gap-2">
          {value.items.map((item) => (
            <li key={item} className="flex max-w-full items-center rounded-md border pl-3 text-sm">
              <span className="min-w-0 wrap-anywhere">{item}</span>
              <Button
                variant="ghost"
                type="button"
                className="size-11 p-0 md:size-9"
                onClick={(event) => {
                  focusField(event.currentTarget.form, name);
                  setRefused(undefined);
                  onChange({ ...value, items: value.items.filter((other) => other !== item) });
                  setNews(`${item}: item removido.`);
                }}
              >
                <X aria-hidden />
                <span className="sr-only">Remover {item}</span>
              </Button>
            </li>
          ))}
        </ul>
      )}
      <p role="status" className="sr-only">
        {news}
      </p>
    </div>
  );
}
