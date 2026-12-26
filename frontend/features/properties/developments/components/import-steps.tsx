"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { FileSpreadsheet } from "lucide-react";
import { useEffect, useId, useRef } from "react";
import { Controller, useForm, useWatch, type FieldPath, type FieldValues, type UseFormReturn } from "react-hook-form";
import { z } from "zod";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useAskBeforeClosing } from "@/components/shared/form-sheet";
import { useEarlyStep } from "@/components/shared/form-steps";
import { formatMoney } from "@/components/shared/money";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { FloorPlan } from "../api/use-developments";
import {
  exampleOf,
  groupRows,
  importPrices,
  offersOf,
  pricedRows,
  rowsByPlan,
  rowsText,
  suggestedPlan,
  type AmountExample,
  type Columns,
  type Imported,
  type PlanGroup,
  type PricePick,
  type Way,
} from "../spreadsheet/prices";
import { readSpreadsheet } from "../spreadsheet/read-spreadsheet";
import { columnName, problems, SpreadsheetError, type Cell, type Table } from "../spreadsheet/table";
import type { SheetInfo } from "../spreadsheet/xlsx";

const previewRows = 20;
const mostGroups = 200;
const notUsed = "none";
const withoutTitles = "0";
const leftPage = "A planilha foi fechada quando você saiu da página. Escolha o arquivo de novo.";

// The groups are the same in both ways, in the same order: only their amounts change.
type Matched = {
  file: File;
  sheet?: number;
  chosen: ChosenColumns;
  byWay: Record<Way, PlanGroup[]>;
  way?: Way;
  example?: AmountExample;
  withoutValue: ReturnType<typeof pricedRows>["withoutValue"];
  choices?: string[];
};
type ChosenColumns = Record<"header" | "plan" | "price" | "down" | "installment", string>;
export type ImportStep =
  | { name: "file"; isReading?: boolean; problem?: string; notice?: string }
  | { name: "sheet"; file: File; sheets: SheetInfo[] }
  | { name: "columns"; file: File; sheet?: number; isHidden: boolean; table: Table; chosen?: ChosenColumns }
  // From here on, only the connected columns are in the memory.
  | ({ name: "amounts" } & Matched)
  | ({ name: "plans"; way: Way } & Matched)
  | ({ name: "prices"; way: Way; choices: string[]; picks?: Record<string, PricePick> } & Matched);

/**
 * From the file to the prices of each floor plan. The spreadsheet may have names of buyers: it is only in `step`, and it is
 * dropped when the sheet closes or the page is left. Nothing here is `data-dirty`, so that the still copy of the page does
 * not take it either. When it `isDone` it draws nothing, and stays only for who comes back from the prices.
 */
export function ImportSteps({
  plans,
  step,
  setStep,
  isDone,
  onDone,
}: {
  plans: FloorPlan[];
  step: ImportStep;
  setStep: React.Dispatch<React.SetStateAction<ImportStep>>;
  isDone: boolean;
  onDone: (imported: Imported) => void;
}) {
  const reading = useRef<AbortController>(undefined);
  useAskBeforeClosing(!isDone && step.name !== "file");

  // Next keeps the pages that were left, with their state.
  useEffect(
    () => () => {
      reading.current?.abort();
      setStep((now) => (now.name === "file" && !now.isReading ? now : { name: "file", notice: leftPage }));
    },
    [setStep],
  );

  async function read(file: File, sheet?: number, chosen?: ChosenColumns) {
    reading.current?.abort();
    const { signal } = (reading.current = new AbortController());
    setStep({ name: "file", isReading: true });
    try {
      const { sheets, table } = await readSpreadsheet(file, sheet, signal);
      if (signal.aborted) return;
      const isHidden = sheets[sheet ?? 0]?.isHidden ?? false;
      setStep(table ? { name: "columns", file, sheet, isHidden, table, chosen } : { name: "sheet", file, sheets });
    } catch (error) {
      if (signal.aborted) return;
      setStep({ name: "file", problem: error instanceof SpreadsheetError ? error.message : problems.damaged });
    }
  }

  if (isDone) return null;
  if (step.name === "file") return <FileStep {...step} onChoose={(file) => void read(file)} />;
  const backToFile = () => setStep({ name: "file" });
  if (step.name === "sheet") {
    return <SheetStep sheets={step.sheets} onBack={backToFile} onNext={(sheet) => void read(step.file, sheet)} />;
  }
  if (step.name === "columns") {
    const { file, sheet } = step;
    return (
      <ColumnsStep
        table={step.table}
        isHidden={step.isHidden}
        chosen={step.chosen}
        onBack={backToFile}
        onNext={(matched) =>
          setStep(
            matched.example
              ? { name: "amounts", file, sheet, ...matched }
              : { name: "plans", file, sheet, ...matched, way: "thousands" },
          )
        }
      />
    );
  }
  const { byWay, example } = step;
  const backToColumns = () => void read(step.file, step.sheet, step.chosen);
  if (step.name === "amounts") {
    return (
      <AmountsStep
        example={example}
        way={step.way}
        onBack={backToColumns}
        onNext={(way) => setStep({ ...step, name: "plans", way })}
      />
    );
  }
  const { way } = step;
  const groups = byWay[way];
  function finish(choices: string[], picks: Record<string, PricePick>) {
    const pricesOf = (each: Way) => importPrices(plans, byWay[each], choices, picks);
    onDone({ byWay: { thousands: pricesOf("thousands"), decimals: pricesOf("decimals") }, way, example });
  }
  if (step.name === "plans") {
    return (
      <PlansStep
        plans={plans}
        groups={groups}
        withoutValue={step.withoutValue}
        choices={step.choices}
        onBack={() => {
          if (example) setStep({ ...step, name: "amounts" });
          else backToColumns();
        }}
        onNext={(choices) => {
          const hasToPick = rowsByPlan(plans, groups, choices).some(({ rows }) => offersOf(rows).length > 1);
          if (hasToPick) setStep({ ...step, name: "prices", choices });
          else {
            setStep({ ...step, choices });
            finish(choices, {});
          }
        }}
      />
    );
  }
  const { choices } = step;
  return (
    <PricesStep
      plans={plans}
      groups={groups}
      choices={choices}
      picks={step.picks}
      onBack={() => setStep({ ...step, name: "plans" })}
      onNext={(picks) => {
        setStep({ ...step, picks });
        finish(choices, picks);
      }}
    />
  );
}

export function StepTitle({ children }: { children: React.ReactNode }) {
  return (
    <h3 ref={focusOnMount} tabIndex={-1} className="text-base font-semibold">
      {children}
    </h3>
  );
}

function StepForm({ onSubmit, onBack, children }: { onSubmit: () => Promise<void>; onBack: () => void; children: React.ReactNode }) {
  // Each step is a form of its own, born after the press of the one before.
  const isEarly = useEarlyStep(true, false);
  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        void onSubmit();
      }}
    >
      {children}
      <Button type="button" variant="outline" className="h-11 md:h-9" onClick={onBack}>
        Voltar
      </Button>
      <FormSheetFooter dirty={false} pending={false} disabled={isEarly}>
        Continuar
      </FormSheetFooter>
    </form>
  );
}

function SelectField<Values extends FieldValues>({
  form,
  name,
  label,
  help,
  options,
  emptyLabel = "Escolha",
}: {
  form: UseFormReturn<Values>;
  name: FieldPath<Values>;
  label: string;
  help?: React.ReactNode;
  options: { value: string; label: string }[];
  emptyLabel?: string;
}) {
  const { error } = form.getFieldState(name, form.formState);
  return (
    <FormField label={label} help={help} error={error?.message}>
      {(control) => (
        <NativeSelect {...control} {...form.register(name)}>
          <NativeSelectOption value="">{emptyLabel}</NativeSelectOption>
          {options.map((option) => (
            <NativeSelectOption key={option.value} value={option.value}>
              {option.label}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

function FileStep({
  isReading = false,
  problem,
  notice,
  onChoose,
}: {
  isReading?: boolean;
  problem?: string;
  notice?: string;
  onChoose: (file: File) => void;
}) {
  const helpId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  return (
    <div className="space-y-4">
      <StepTitle>Escolha o arquivo</StepTitle>
      {problem && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{problem}</FormAlert>
        </div>
      )}
      {notice && <p className="text-sm">{notice}</p>}
      <div id={helpId} className="space-y-2 text-sm text-muted-foreground">
        <p>Planilha da construtora em XLSX ou CSV, até 5 MB. PDF não: esse ainda é digitado.</p>
        <p>O arquivo é lido aqui no seu navegador. Ele não é enviado nem guardado.</p>
        <p>Se a planilha usa fórmulas, abra e salve no Excel antes de importar.</p>
      </div>
      <input
        ref={inputRef}
        type="file"
        accept=".xlsx,.csv"
        hidden
        aria-label="Planilha"
        onChange={(event) => {
          const chosen = event.target.files?.[0];
          if (chosen) onChoose(chosen);
          event.target.value = "";
        }}
      />
      <Button
        type="button"
        variant="outline"
        className="h-11 aria-disabled:opacity-50 md:h-9"
        aria-describedby={helpId}
        aria-disabled={isReading}
        onClick={() => {
          if (!isReading) inputRef.current?.click();
        }}
      >
        <FileSpreadsheet aria-hidden />
        Escolher arquivo
      </Button>
      <p role="status" className="text-sm empty:sr-only">
        {isReading && "Lendo a planilha…"}
      </p>
      <SheetClose asChild>
        <Button type="button" variant="outline" className="h-11 md:h-9">
          Cancelar
        </Button>
      </SheetClose>
    </div>
  );
}

function SheetStep({ sheets, onBack, onNext }: { sheets: SheetInfo[]; onBack: () => void; onNext: (sheet: number) => void }) {
  const form = useForm({
    resolver: zodResolver(z.object({ sheet: z.string().min(1, "Escolha a aba.") })),
    defaultValues: { sheet: "" },
  });
  return (
    <StepForm onBack={onBack} onSubmit={form.handleSubmit(({ sheet }) => onNext(Number(sheet)))}>
      <StepTitle>Qual aba tem os preços?</StepTitle>
      <SelectField
        form={form}
        name="sheet"
        label="Aba"
        options={sheets.map(({ name, isHidden }, index) => ({
          value: String(index),
          label: isHidden ? `${name} (oculta no Excel)` : name,
        }))}
      />
    </StepForm>
  );
}

export const howAmountsAre = "Como estão os preços nesta planilha?";

export function AmountWay({
  example,
  ...field
}: { example: AmountExample } & Omit<React.ComponentProps<typeof RadioField>, "options">) {
  const option = (way: Way) => ({ value: way, label: `${example.text} é R$ ${example[way]}` });
  return <RadioField {...field} options={[option("thousands"), option("decimals")]} />;
}

function AmountsStep({
  example,
  way,
  onBack,
  onNext,
}: {
  example: AmountExample | undefined;
  way: Way | undefined;
  onBack: () => void;
  onNext: (way: Way) => void;
}) {
  const form = useForm<{ way: string }>({
    resolver: zodResolver(z.object({ way: z.string().min(1, "Escolha como ler os preços.") })),
    defaultValues: { way: way ?? "" },
  });
  return (
    <StepForm onBack={onBack} onSubmit={form.handleSubmit((values) => onNext(values.way as Way))}>
      <StepTitle>{howAmountsAre}</StepTitle>
      {example && (
        <Controller
          control={form.control}
          name="way"
          render={({ field: { ref, value, onChange }, fieldState }) => (
            <AmountWay
              ref={ref}
              example={example}
              legend={`Quanto é ${example.text}?`}
              help="A resposta vale para todos os valores escritos assim."
              value={value}
              onValueChange={onChange}
              error={fieldState.error?.message}
            />
          )}
        />
      )}
    </StepForm>
  );
}

const columnsSchema = z
  .object({
    header: z.string().min(1, "Escolha a linha dos títulos."),
    plan: z.string().min(1, "Escolha a coluna da planta."),
    price: z.string().min(1, "Escolha a coluna do preço."),
    down: z.string(),
    installment: z.string(),
  })
  .superRefine((values, context) => {
    const seen = new Set<string>();
    for (const name of ["plan", "price", "down", "installment"] as const) {
      const column = values[name];
      if (column && seen.has(column)) context.addIssue({ code: "custom", path: [name], message: "Esta coluna já foi escolhida." });
      seen.add(column);
    }
  });

const cellText = (cell: Cell | undefined) =>
  cell?.kind === "number" ? cell.value.toLocaleString("pt-BR", { maximumFractionDigits: 2 }) : (cell?.text ?? "");
const cut = (text: string, most: number) => (text.length > most ? `${text.slice(0, most)}…` : text);
const columnOf = (value: string) => (value ? Number(value) : undefined);

function ColumnsStep({
  table,
  isHidden,
  chosen: before,
  onBack,
  onNext,
}: {
  table: Table;
  isHidden: boolean;
  chosen: ChosenColumns | undefined;
  onBack: () => void;
  onNext: (matched: Omit<Matched, "file" | "sheet">) => void;
}) {
  const form = useForm({
    resolver: zodResolver(columnsSchema),
    defaultValues: before ?? { header: "", plan: "", price: "", down: "", installment: "" },
  });
  const header = Number(useWatch({ control: form.control, name: "header" }));
  const sample = table.rows.slice(0, previewRows);
  const columns = [...new Set(table.rows.flatMap((row) => [...row.cells.keys()]))].sort((one, other) => one - other);
  const titles = sample.find((row) => row.number === header)?.cells;
  const options = columns.map((column) => {
    const title = cellText(titles?.get(column));
    return { value: String(column), label: `Coluna ${columnName(column)}${title && `: ${cut(title, 40)}`}` };
  });
  const hasHidden =
    isHidden ||
    table.rows.some((row) => row.isHidden) ||
    columns.some((column) => table.hiddenColumns.some(({ from, to }) => from <= column && column <= to));

  function next(values: z.infer<typeof columnsSchema>) {
    const chosen: Columns = {
      header: Number(values.header),
      plan: Number(values.plan),
      price: Number(values.price),
      down: columnOf(values.down),
      installment: columnOf(values.installment),
    };
    const example = exampleOf(table, chosen);
    const groupsIn = (way: Way) =>
      groupRows(pricedRows(table, chosen, example && { separator: example.separator, way }).rows);
    const { rows, withoutValue } = pricedRows(table, chosen);
    const groups = groupRows(rows);
    if (!rows.some(({ price }) => price.cents !== undefined || price.problem)) {
      form.setError("price", { message: "Esta coluna não tem valores depois dos títulos." }, { shouldFocus: true });
    } else if (groups.length > mostGroups) {
      const message = `Esta coluna tem ${groups.length} textos diferentes. Escolha a que diz o tipo da planta, e não a unidade.`;
      form.setError("plan", { message }, { shouldFocus: true });
    } else onNext({ byWay: { thousands: groupsIn("thousands"), decimals: groupsIn("decimals") }, example, withoutValue, chosen: values });
  }

  return (
    <StepForm onBack={onBack} onSubmit={form.handleSubmit(next)}>
      <div className="space-y-2">
        <StepTitle>O que há em cada coluna?</StepTitle>
        {hasHidden && <p className="text-sm">A planilha tem partes ocultas no Excel. Confira se não são preços antigos.</p>}
      </div>
      <Sample rows={sample} columns={columns} total={table.rows.length} />
      <SelectField
        form={form}
        name="header"
        label="Linha dos títulos"
        options={[
          { value: withoutTitles, label: "Sem títulos" },
          ...sample.map(({ number, cells }) => ({
            value: String(number),
            label: `Linha ${number}: ${cut([...cells.values()].map(cellText).filter(Boolean).join(", "), 60)}`,
          })),
        ]}
      />
      <div className="grid grid-cols-1 items-start gap-6 sm:grid-cols-2">
        <SelectField form={form} name="plan" label="Planta" help="O tipo, e não o número da unidade." options={options} />
        <SelectField form={form} name="price" label="Preço" options={options} />
        <SelectField form={form} name="down" label="Entrada (opcional)" emptyLabel="Não usar" options={options} />
        <SelectField form={form} name="installment" label="Parcela por mês (opcional)" emptyLabel="Não usar" options={options} />
      </div>
    </StepForm>
  );
}

function Sample({ rows, columns, total }: { rows: Table["rows"]; columns: number[]; total: number }) {
  return (
    <div className="space-y-2">
      {total > rows.length && (
        <p className="text-sm text-muted-foreground tabular-nums">
          As primeiras {rows.length} de {total.toLocaleString("pt-BR")} linhas.
        </p>
      )}
      <div
        role="region"
        aria-label="Primeiras linhas da planilha"
        tabIndex={0}
        className="relative max-h-80 overflow-auto rounded-lg border focus-visible:-outline-offset-2"
      >
        <table className="w-full text-sm">
          <caption className="sr-only">Primeiras linhas da planilha</caption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Linha</TableHead>
              {columns.map((column) => (
                <TableHead key={column} scope="col">
                  {columnName(column)}
                </TableHead>
              ))}
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map(({ number, cells }) => (
              <TableRow key={number}>
                <TableHead scope="row" className="tabular-nums">
                  {number}
                </TableHead>
                {columns.map((column) => (
                  <TableCell key={column} className="max-w-56 truncate tabular-nums">
                    {cellText(cells.get(column))}
                  </TableCell>
                ))}
              </TableRow>
            ))}
          </TableBody>
        </table>
      </div>
    </div>
  );
}

function groupHelp(rows: PlanGroup["rows"], isSuggested: boolean) {
  const offers = offersOf(rows);
  const [lowest, highest] = [offers.at(0), offers.at(-1)];
  const prices =
    lowest && highest && lowest !== highest
      ? `R$ ${formatMoney(lowest.cents)} a R$ ${formatMoney(highest.cents)}`
      : lowest
        ? `R$ ${formatMoney(lowest.cents)}`
        : "sem preço que dê para ler";
  const lines = rowsText(rows);
  return `${lines[0].toUpperCase()}${lines.slice(1)}: ${prices}.${isSuggested ? " Sugestão pelo nome igual. Confira." : ""}`;
}

const plansSchema = z.object({ choices: z.array(z.string().min(1, "Escolha a planta ou “Não usar”.")) });

function PlansStep({
  plans,
  groups,
  withoutValue,
  choices,
  onBack,
  onNext,
}: {
  plans: FloorPlan[];
  groups: PlanGroup[];
  withoutValue: ReturnType<typeof pricedRows>["withoutValue"];
  choices: string[] | undefined;
  onBack: () => void;
  onNext: (choices: string[]) => void;
}) {
  const suggested = groups.map(({ name }) => suggestedPlan(name, plans));
  const form = useForm({
    resolver: zodResolver(plansSchema),
    defaultValues: { choices: choices ?? suggested.map((id) => id ?? "") },
  });
  const chosen = useWatch({ control: form.control, name: "choices" });
  const options = [{ value: notUsed, label: "Não usar" }, ...plans.map(({ id, name }) => ({ value: id, label: name }))];

  function next(values: z.infer<typeof plansSchema>) {
    if (values.choices.some((choice) => choice !== notUsed)) return onNext(values.choices);
    form.setError("choices.0", { message: "Escolha a planta de pelo menos uma linha." }, { shouldFocus: true });
  }

  return (
    <StepForm onBack={onBack} onSubmit={form.handleSubmit(next)}>
      <div className="space-y-2">
        <StepTitle>Qual é a planta de cada linha?</StepTitle>
        <p className="text-sm text-muted-foreground">
          Uma planta que falta aqui precisa ser cadastrada antes no empreendimento. Nenhuma é criada pela planilha.
        </p>
        {withoutValue.length > 0 && (
          <p className="text-sm text-muted-foreground tabular-nums">Sem nenhum valor, de fora: {rowsText(withoutValue)}.</p>
        )}
      </div>
      {groups.map(({ name, rows }, index) => (
        <SelectField
          key={index}
          form={form}
          name={`choices.${index}`}
          label={name ? cut(name, 80) : "Sem nome de planta"}
          help={groupHelp(rows, suggested[index] !== undefined && chosen[index] === suggested[index])}
          options={options}
        />
      ))}
    </StepForm>
  );
}

function PricesStep({
  plans,
  groups,
  choices,
  picks,
  onBack,
  onNext,
}: {
  plans: FloorPlan[];
  groups: PlanGroup[];
  choices: string[];
  picks: Record<string, PricePick> | undefined;
  onBack: () => void;
  onNext: (picks: Record<string, PricePick>) => void;
}) {
  const open = rowsByPlan(plans, groups, choices).flatMap(({ plan, rows }) => {
    const offers = offersOf(rows);
    return offers.length > 1 ? [{ plan, offers }] : [];
  });
  const form = useForm<{ picks: Record<string, string> }>({
    resolver: zodResolver(z.object({ picks: z.record(z.string(), z.string().min(1, "Escolha o preço.")) })),
    defaultValues: { picks: Object.fromEntries(open.map(({ plan }) => [plan.id, picks?.[plan.id] ?? ""])) },
  });
  return (
    <StepForm onBack={onBack} onSubmit={form.handleSubmit(({ picks }) => onNext(picks as Record<string, PricePick>))}>
      <div className="space-y-2">
        <StepTitle>Qual preço vale para a planta?</StepTitle>
        <p className="text-sm text-muted-foreground">A planilha tem mais de um preço para a mesma planta.</p>
      </div>
      {open.map(({ plan, offers }) => {
        const [lowest, highest] = [offers[0], offers[offers.length - 1]];
        const describe = ({ rows }: typeof lowest) => {
          const lines = rowsText(rows);
          return `${lines[0].toUpperCase()}${lines.slice(1)}`;
        };
        return (
          <Controller
            key={plan.id}
            control={form.control}
            name={`picks.${plan.id}`}
            render={({ field: { ref, value, onChange }, fieldState }) => (
              <RadioField
                ref={ref}
                legend={plan.name}
                help={`${offers.length} preços diferentes.`}
                value={value}
                onValueChange={onChange}
                error={fieldState.error?.message}
                options={[
                  { value: "lowest", label: `O menor: R$ ${formatMoney(lowest.cents)}`, description: describe(lowest) },
                  { value: "highest", label: `O maior: R$ ${formatMoney(highest.cents)}`, description: describe(highest) },
                  { value: "typed", label: "Deixar vazio e digitar" },
                ]}
              />
            )}
          />
        );
      })}
    </StepForm>
  );
}
