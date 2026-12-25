import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ChevronDown } from "lucide-react";
import { Combobox } from "@/components/shared/combobox";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { calculate, namesOf, toSaved, toTyped, type Card as EngineCard, type Unit } from "@/lib/formula/panel";
import type { Card } from "../catalog";
import { examplesFor, formatOf, functionNames, insertAt, suggestionsFor } from "../formula-writing";
import { SizeFields, widthName } from "./card-form";
import { FormulaResult } from "./panel-card";

// The title that a new formula is born with: nobody wrote it.
const readyTitle = "Minha conta";
// Each letter would calculate the whole panel.
const pause = 400;
const summary =
  "flex min-h-11 cursor-pointer list-none items-center gap-1 rounded-md py-1 text-sm font-medium focus-visible:outline-2 focus-visible:outline-ring md:min-h-9 [&::-webkit-details-marker]:hidden";
const arrow = <ChevronDown className="size-4 shrink-0 transition-transform group-open:rotate-180" aria-hidden />;
const units = [
  { value: "money", label: "Dinheiro (R$)" },
  { value: "number", label: "Número" },
  { value: "percent", label: "Porcentagem (%)" },
];
const row = "h-auto min-h-11 w-full flex-col items-start gap-0.5 px-2 py-2 text-left font-normal whitespace-normal md:min-h-9";

export function FormulaForm({
  start,
  isNew,
  cards,
  engine,
  detailOf,
  isReading,
  submitLabel,
  onApply,
}: {
  start: Card;
  isNew: boolean;
  // Of the panel. A new formula is not there yet.
  cards: Card[];
  engine: EngineCard[];
  // What tells apart two cards with the same title.
  detailOf: (cardId: string) => string | undefined;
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
  const { names, examples } = useMemo(() => {
    // With this formula, as in what is saved: its own title may be what gives a number to the name of another card.
    const names = namesOf(all);
    names.delete(id);
    return { names, examples: examplesFor(id, all) };
  }, [all, id]);
  const [first] = useState(() => (isNew ? "=" : toTyped(start.text ?? "", all)));
  const [typed, setTyped] = useState(first);
  const [settled, setSettled] = useState(first);
  const [title, setTitle] = useState(start.title ?? "");
  const [size, setSize] = useState({ width: start.width, height: start.height });
  const [chosen, setChosen] = useState<Unit | undefined>(start.format ?? undefined);
  const [isTried, setTried] = useState(false);
  // What the person had written, while an example is in its place.
  const [replaced, setReplaced] = useState<{ typed: string; title: string; chosen: Unit | undefined }>();
  const [suggested, setSuggested] = useState<ReturnType<typeof suggestionsFor>>();
  const input = useRef<HTMLInputElement>(null);
  const caret = useRef<number>(undefined);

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

  const outcome = useMemo(() => toSaved(settled, id, all), [settled, id, all]);
  const saved = "saved" in outcome ? outcome.saved : undefined;
  const unit = chosen ?? (saved === undefined ? "number" : formatOf(saved, cards));
  const result = useMemo(
    () => (saved === undefined ? undefined : calculate(all.map((card) => (card.id === id ? { id, title: card.title, formula: saved, unit } : card))).get(id)),
    [saved, unit, all, id],
  );
  const isBlank = settled.replace("=", "").trim() === "";
  const message = "message" in outcome && (!isBlank || isTried) ? outcome.message : undefined;

  const shownTitle = title.replace(/\s+/g, " ").trim() || readyTitle;

  function write(text: string, at?: number) {
    caret.current = at;
    setTyped(text);
    setSuggested(undefined);
    setReplaced(undefined);
  }

  const isOfExample = (text: string) => examples.some((example) => example.title === text.trim());

  function putExample(example: (typeof examples)[number]) {
    const isOwn = typed.replace("=", "").trim() !== "" && examples.every(({ text }) => text !== typed);
    write(example.text, example.text.length);
    setReplaced(isOwn ? { typed, title, chosen } : replaced);
    if (shownTitle === readyTitle || isOfExample(title)) setTitle(example.title);
    setChosen(example.format);
  }

  function undoExample(before: NonNullable<typeof replaced>) {
    write(before.typed, before.typed.length);
    if (isOfExample(title)) setTitle(before.title);
    setChosen(before.chosen);
  }

  function insert(text: string, replaced = 0) {
    const next = insertAt(typed, input.current?.selectionStart ?? typed.length, text, replaced);
    write(next.text, next.caret);
  }

  function submit(event: React.FormEvent) {
    event.preventDefault();
    setTried(true);
    setSettled(typed);
    const now = toSaved(typed, id, all);
    if ("message" in now) return input.current?.focus();
    onApply({
      ...start,
      title: shownTitle,
      ...size,
      text: now.saved,
      format: chosen ?? formatOf(now.saved, cards),
    });
  }

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      <FormField label="Fórmula" error={message}>
        {(control) => (
          <Combobox
            {...control}
            ref={input}
            autoCapitalize="none"
            className="font-mono"
            value={typed}
            options={(suggested?.found ?? []).map((one) => {
              const cited = [...names].find(([, name]) => one.text === `[${name}]`)?.[0];
              return { ...one, about: (cited && detailOf(cited)) || one.about, key: one.text };
            })}
            onType={(text, field) => {
              write(text);
              setSuggested(suggestionsFor(text.slice(0, field.selectionStart ?? text.length), all, id));
            }}
            onPick={({ text }) => insert(text, suggested?.typed)}
          />
        )}
      </FormField>
      <div role="status" className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm empty:sr-only">
        {replaced && (
          <>
            <span>O exemplo entrou no lugar da sua fórmula.</span>
            <Button type="button" variant="outline" className="h-11 md:h-9" onClick={() => undoExample(replaced)}>
              Desfazer
            </Button>
          </>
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
      <FormField label="Título" help="Não escreva nome de pessoa.">
        {(control) => <Input {...control} autoComplete="off" maxLength={60} value={title} onChange={(event) => setTitle(event.target.value)} />}
      </FormField>
      <div className="divide-y border-y">
        {examples.length > 0 && (
          <details className="group">
            <summary className={summary}>Exemplos prontos{arrow}</summary>
            <ul className="pb-2">
              {examples.map((example) => (
                <li key={example.title}>
                  <Button
                    type="button"
                    variant="ghost"
                    className={row}
                    onClick={() => putExample(example)}
                  >
                    <span>{example.title}</span>
                    <code className="text-xs wrap-anywhere text-muted-foreground">{example.text}</code>
                  </Button>
                </li>
              ))}
            </ul>
          </details>
        )}
        <details className="group">
          <summary className={summary}>Usar um cartão{arrow}</summary>
          {names.size === 0 && <p className="pb-3 text-sm text-muted-foreground">O painel está vazio. Ponha um cartão antes.</p>}
          <div className="flex flex-wrap gap-2 pb-3">
            {[...names].map(([card, name]) => (
              <Button key={card} type="button" variant="outline" className="h-auto min-h-11 max-w-full whitespace-normal wrap-anywhere md:min-h-9" onClick={() => insert(`[${name}]`)}>
                {name}
                {detailOf(card) && ` · ${detailOf(card)}`}
              </Button>
            ))}
          </div>
        </details>
        <details className="group">
          <summary className={summary}>Funções{arrow}</summary>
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
        <details className="group">
          <summary className={summary}>
            <span className="min-w-0">
              Formato e tamanho
              <span className="block text-xs font-normal wrap-anywhere text-muted-foreground">
                {[units.find(({ value }) => value === unit)?.label, widthName(size.width)].filter(Boolean).join(" · ")}
              </span>
            </span>
            {arrow}
          </summary>
          <div className="space-y-6 pt-2 pb-4">
            <RadioField legend="Mostrar como" value={unit} onValueChange={(format) => setChosen(format as Unit)} options={units} />
            <SizeFields card={{ ...start, ...size }} onChange={(part) => setSize({ ...size, ...part })} />
          </div>
        </details>
      </div>
      <FormSheetFooter
        dirty={typed !== first || title !== (start.title ?? "") || size.width !== start.width || size.height !== start.height || chosen !== (start.format ?? undefined)}
        pending={false}
      >
        {submitLabel}
      </FormSheetFooter>
    </form>
  );
}
