import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { cn } from "cn";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { calculate, namesOf, toSaved, toTyped, type Card as EngineCard, type Unit } from "@/lib/formula/panel";
import type { Card } from "../catalog";
import { examplesFor, formatOf, functionNames, insertAt, suggestionsFor } from "../formula-writing";
import { WidthField } from "./card-form";
import { FormulaResult } from "./panel-card";

// Each letter would calculate the whole panel.
const pause = 400;
const summary = "flex min-h-11 cursor-pointer items-center text-sm font-medium md:min-h-9";
const row = "h-auto min-h-11 w-full flex-col items-start gap-0.5 px-2 py-2 text-left font-normal whitespace-normal md:min-h-9";

export function FormulaForm({
  start,
  isNew,
  cards,
  engine,
  isReading,
  submitLabel,
  onApply,
}: {
  start: Card;
  isNew: boolean;
  // Of the panel. A new formula is not there yet.
  cards: Card[];
  engine: EngineCard[];
  isReading: boolean;
  submitLabel: string;
  onApply: (card: Card) => void;
}) {
  const { id } = start;
  // The formula itself has a name too: citing it is told as what it is.
  const all = useMemo<EngineCard[]>(
    () => (isNew ? [...engine, { id, title: "Fórmula", formula: "", unit: "number" }] : engine),
    [engine, id, isNew],
  );
  // Not at each letter: the examples read every formula of the panel again.
  const { others, names, examples } = useMemo(() => {
    const others = all.filter((card) => card.id !== id);
    return { others, names: namesOf(others), examples: examplesFor(id, all) };
  }, [all, id]);
  const [first] = useState(() => (isNew ? "=" : toTyped(start.text ?? "", all)));
  const [typed, setTyped] = useState(first);
  const [settled, setSettled] = useState(first);
  const [title, setTitle] = useState(start.title ?? "");
  const [width, setWidth] = useState(start.width);
  const [chosen, setChosen] = useState<Unit | undefined>(start.format ?? undefined);
  const [isTried, setTried] = useState(false);
  const [suggested, setSuggested] = useState<ReturnType<typeof suggestionsFor>>();
  const [place, setPlace] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const caret = useRef<number>(undefined);
  const listId = useId();
  const found = suggested?.found ?? [];
  const isOpen = found.length > 0;

  useEffect(() => {
    if (!isNew) return;
    input.current?.focus();
    input.current?.setSelectionRange(1, 1);
  }, [isNew]);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(typed), pause);
    return () => clearTimeout(timer);
  }, [typed]);
  useLayoutEffect(() => {
    if (caret.current === undefined) return;
    input.current?.focus();
    input.current?.setSelectionRange(caret.current, caret.current);
    caret.current = undefined;
  }, [typed]);
  useEffect(() => {
    if (!isOpen) return;
    // The sheet listens on the document and would close: the first Escape is of the list.
    const close = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      setSuggested(undefined);
    };
    window.addEventListener("keydown", close, true);
    return () => window.removeEventListener("keydown", close, true);
  }, [isOpen]);

  const outcome = useMemo(() => toSaved(settled, id, all), [settled, id, all]);
  const saved = "saved" in outcome ? outcome.saved : undefined;
  const unit = chosen ?? (saved === undefined ? "number" : formatOf(saved, cards));
  const result = useMemo(
    () => (saved === undefined ? undefined : calculate(all.map((card) => (card.id === id ? { id, title: card.title, formula: saved, unit } : card))).get(id)),
    [saved, unit, all, id],
  );
  const isBlank = settled.replace("=", "").trim() === "";
  const message = "message" in outcome && (!isBlank || isTried) ? outcome.message : undefined;

  function write(text: string, at?: number) {
    caret.current = at;
    setTyped(text);
    setSuggested(undefined);
  }

  function insert(text: string, replaced = 0) {
    const next = insertAt(typed, input.current?.selectionStart ?? typed.length, text, replaced);
    write(next.text, next.caret);
  }

  function suggest(field: HTMLInputElement) {
    setSuggested(suggestionsFor(field.value.slice(0, field.selectionStart ?? field.value.length), others));
    setPlace(0);
  }

  function onKeyDown(event: React.KeyboardEvent) {
    if (!suggested || !isOpen) return;
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step) setPlace((place + step + found.length) % found.length);
    else if (event.key === "Enter") insert(found[place].text, suggested.typed);
    else return;
    event.preventDefault();
  }

  function submit(event: React.FormEvent) {
    event.preventDefault();
    setTried(true);
    setSettled(typed);
    const now = toSaved(typed, id, all);
    if ("message" in now) return input.current?.focus();
    onApply({
      ...start,
      title: title.replace(/\s+/g, " ").trim() || "Minha conta",
      width,
      text: now.saved,
      format: chosen ?? formatOf(now.saved, cards),
    });
  }

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      <div className="relative">
        <FormField label="Fórmula" error={message}>
          {(control) => (
            <Input
              {...control}
              ref={input}
              role="combobox"
              aria-expanded={isOpen}
              aria-controls={isOpen ? listId : undefined}
              aria-autocomplete="list"
              aria-activedescendant={isOpen ? `${listId}-${place}` : undefined}
              autoComplete="off"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
              className="font-mono"
              value={typed}
              onChange={(event) => {
                write(event.target.value);
                suggest(event.target);
              }}
              onKeyDown={onKeyDown}
              onBlur={() => setSuggested(undefined)}
            />
          )}
        </FormField>
        {isOpen && (
          <ul
            id={listId}
            role="listbox"
            aria-label="Sugestões"
            className="absolute inset-x-0 z-10 mt-1 max-h-60 overflow-y-auto rounded-md border bg-popover p-1 text-popover-foreground shadow-md"
          >
            {found.map(({ name, about, text }, index) => (
              <li
                key={text}
                id={`${listId}-${index}`}
                ref={index === place ? (item) => item?.scrollIntoView?.({ block: "nearest" }) : undefined}
                role="option"
                aria-label={`${name}, ${about}`}
                aria-selected={index === place}
                className={cn("flex min-h-11 cursor-pointer flex-wrap items-center gap-x-3 rounded-sm px-2 py-1 text-sm md:min-h-9", index === place && "bg-accent text-accent-foreground")}
                // The field keeps the focus, and the cursor its place.
                onPointerDown={(event) => event.preventDefault()}
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => insert(text, suggested?.typed)}
              >
                <span className="min-w-0 font-medium wrap-anywhere">{name}</span>
                <span className="text-xs">{about}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
      <section aria-label="Como vai ficar" className="space-y-1 rounded-lg border p-3">
        <h3 className="text-sm font-medium">Como vai ficar</h3>
        <div role="status">
          {message && <p className="sr-only">{message}</p>}
          {!result ? (
            <p className="text-sm text-muted-foreground">O resultado aparece quando a fórmula estiver certa.</p>
          ) : result.state === "loading" ? (
            <p className="text-sm text-muted-foreground">
              {isReading ? "Lendo os números…" : "A conta usa um cartão que ainda não foi lido. O resultado aparece quando você tocar em Pronto."}
            </p>
          ) : (
            <FormulaResult result={result} />
          )}
        </div>
      </section>
      <section aria-label="Usar um cartão" className="space-y-2">
        <h3 className="text-sm font-medium">Usar um cartão</h3>
        {names.size === 0 && <p className="text-sm text-muted-foreground">O painel está vazio. Ponha um cartão antes.</p>}
        <div className="flex flex-wrap gap-2">
          {[...names].map(([card, name]) => (
            <Button key={card} type="button" variant="outline" className="h-auto min-h-11 max-w-full whitespace-normal wrap-anywhere md:min-h-9" onClick={() => insert(`[${name}]`)}>
              {name}
            </Button>
          ))}
        </div>
      </section>
      <div className="divide-y border-y">
        {examples.length > 0 && (
          <details open={isNew}>
            <summary className={summary}>Exemplos prontos</summary>
            <ul className="pb-2">
              {examples.map((example) => (
                <li key={example.title}>
                  <Button
                    type="button"
                    variant="ghost"
                    className={row}
                    onClick={() => {
                      write(example.text, example.text.length);
                      setTitle(example.title);
                      setChosen(example.format);
                    }}
                  >
                    <span>{example.title}</span>
                    <code className="text-xs wrap-anywhere text-muted-foreground">{example.text}</code>
                  </Button>
                </li>
              ))}
            </ul>
          </details>
        )}
        <details>
          <summary className={summary}>Funções</summary>
          <ul className="pb-2">
            {functionNames.map(([name, about]) => (
              <li key={name}>
                <Button type="button" variant="ghost" className={row} onClick={() => insert(`${name}()`)}>
                  <code>{name}</code>
                  <span className="text-xs text-muted-foreground">{about}</span>
                </Button>
              </li>
            ))}
          </ul>
          <p className="pb-3 text-xs text-muted-foreground">
            Separe os itens com ponto e vírgula, e escreva os centavos com vírgula: 1234,56. SOMA(10,20) soma só 10,20; para 10 mais 20, escreva
            SOMA(10;20). Não some dinheiro com quantidade: o resultado não quer dizer nada. Confira se os cartões são do mesmo período.
          </p>
        </details>
      </div>
      <FormField label="Título" help="Não escreva nome de pessoa.">
        {(control) => <Input {...control} autoComplete="off" maxLength={60} value={title} onChange={(event) => setTitle(event.target.value)} />}
      </FormField>
      <RadioField
        legend="Mostrar como"
        value={unit}
        onValueChange={(format) => setChosen(format as Unit)}
        options={[
          { value: "money", label: "Dinheiro (R$)" },
          { value: "number", label: "Número" },
          { value: "percent", label: "Porcentagem (%)" },
        ]}
      />
      <WidthField value={width} onChange={setWidth} />
      <FormSheetFooter
        dirty={typed !== first || title !== (start.title ?? "") || width !== start.width || chosen !== (start.format ?? undefined)}
        pending={false}
      >
        {submitLabel}
      </FormSheetFooter>
    </form>
  );
}
