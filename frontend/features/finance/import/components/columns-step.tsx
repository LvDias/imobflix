"use client";

import { useId } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm, useWatch } from "react-hook-form";
import { Money } from "@/components/shared/money-text";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { Book } from "../../shared/api/use-books";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { SelectField } from "../../shared/components/select-field";
import { shownDate } from "../../shared/periods";
import type { ColumnsQuery, StatementColumns } from "../api/imports";
import { useUpload } from "../api/use-upload";
import { columnFields, columnLabels, columnsSchema, exampleOf, type ColumnValues } from "../schemas/import";
import { useLostBook } from "./file-step";
import { StepHeading } from "./step-heading";
import { UploadButton } from "./upload-button";
import type { ImportFlow } from "./use-import-flow";

export function ColumnsStep({ book, flow, headingRef }: { book: Book; flow: ImportFlow; headingRef: HeadingRef }) {
  const { sent, columns } = flow;
  if (!sent?.table || !columns) return null;
  return <ColumnsForm book={book} flow={flow} sent={{ ...sent, table: sent.table }} columns={columns} headingRef={headingRef} />;
}

function ColumnsForm({
  book,
  flow,
  sent,
  columns,
  headingRef,
}: {
  book: Book;
  flow: ImportFlow;
  sent: { file: File; account: string; table: StatementColumns };
  columns: ColumnValues;
  headingRef: HeadingRef;
}) {
  const id = useId();
  const upload = useUpload(book.id);
  const lostBook = useLostBook();
  const form = useForm<ColumnValues, unknown, ColumnsQuery>({
    resolver: zodResolver(columnsSchema),
    defaultValues: columns,
  });
  const values = { ...columns, ...useWatch({ control: form.control }) };
  const { rows } = sent.table;
  const width = Math.max(...rows.map((row) => row.length));
  const names = Array.from({ length: width }, (_, index) => {
    const name = values.has_header ? rows[0]?.[index]?.text.trim() : "";
    return `Coluna ${index + 1}${name ? `: ${name.slice(0, 40)}` : ""}`;
  });
  const options = names.map((label, index) => ({ value: String(index), label }));
  const select = (name: keyof typeof columnLabels) => (
    <SelectField form={form} name={name} label={columnLabels[name]} options={options} />
  );

  const submit = async (query: ColumnsQuery) => {
    const kept = form.getValues();
    flow.keepColumns(kept);
    if (flow.reopenPreview(query)) return;
    try {
      const answer = await upload.send({ file: sent.file, account: sent.account, columns: query });
      if (answer?.import) flow.openSaved(answer.import, {}, query);
    } catch (failure) {
      if (!lostBook(failure) && showFieldFailure(form, failure, columnFields)) upload.reset();
    }
  };

  return (
    <form
      noValidate
      method="post"
      aria-busy={upload.pending}
      className="space-y-6"
      onSubmit={(event) => void form.handleSubmit(submit)(event)}
    >
      <StepHeading name="Colunas" steps={4} headingRef={headingRef}>
        Diga o que há em cada coluna
      </StepHeading>
      {upload.error && <SaveFailure error={upload.error} unconfirmed={false} />}
      <SampleTable rows={rows} names={names} hasHeader={values.has_header} />
      <fieldset disabled={upload.pending} className="max-w-xl min-w-0 space-y-6">
        <div className="flex items-center gap-2">
          <Controller
            control={form.control}
            name="has_header"
            render={({ field: { ref, value, onChange, onBlur } }) => (
              <Checkbox
                ref={ref}
                id={`${id}-header`}
                checked={value}
                onCheckedChange={(checked) => onChange(checked === true)}
                onBlur={onBlur}
              />
            )}
          />
          <Label htmlFor={`${id}-header`} className="min-h-11 font-normal">
            A primeira linha é o cabeçalho
          </Label>
        </div>
        {select("date")}
        {select("description")}
        <Controller
          control={form.control}
          name="kind"
          render={({ field: { value, onChange } }) => (
            <RadioField
              legend="Valor"
              value={value}
              onValueChange={onChange}
              className="gap-0"
              options={[
                { value: "one", label: "Em uma coluna, com sinal" },
                { value: "two", label: "Em duas colunas" },
              ]}
            />
          )}
        />
        {values.kind === "one" ? (
          <SelectField form={form} name="amount" label="Coluna do valor" options={options} />
        ) : (
          <>
            {select("credit")}
            {select("debit")}
          </>
        )}
      </fieldset>
      <Example table={sent.table} values={values} />
      <div className="flex max-w-xl flex-col gap-2 md:flex-row-reverse md:justify-end">
        <UploadButton pending={upload.pending} />
        <Button
          type="button"
          variant="outline"
          className="h-11"
          onClick={() => {
            flow.keepColumns(form.getValues());
            flow.backToFile();
          }}
        >
          Voltar
        </Button>
      </div>
    </form>
  );
}

function SampleTable({ rows, names, hasHeader }: { rows: StatementColumns["rows"]; names: string[]; hasHeader: boolean }) {
  return (
    <div className="space-y-2">
      <p className="text-sm text-muted-foreground">Mostramos as primeiras 5 linhas do arquivo.</p>
      <div
        role="region"
        aria-label="Primeiras linhas do arquivo"
        tabIndex={0}
        className="relative overflow-x-auto rounded-xl border bg-card focus-visible:-outline-offset-2"
      >
        <table className="w-full text-sm">
          <caption className="sr-only">Primeiras linhas do arquivo</caption>
          <TableHeader>
            <TableRow>
              {names.map((name, index) => (
                <TableHead key={index} scope="col" className="max-w-56 truncate px-4">
                  {name}
                </TableHead>
              ))}
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.slice(hasHeader ? 1 : 0).map((row, index) => (
              <TableRow key={index}>
                {names.map((_, column) => (
                  <TableCell key={column} className="max-w-56 truncate px-4 tabular-nums">
                    {row[column]?.text}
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

function Example({ table, values }: { table: StatementColumns; values: ColumnValues }) {
  const example = exampleOf(table, values);
  const hasAmount = values.kind === "one" ? values.amount : values.credit && values.debit;
  if (!example) return null;
  const { date, description, amount } = example;
  return (
    <div className="max-w-xl space-y-1 rounded-lg border bg-card px-4 py-3 text-sm">
      <p className="font-semibold">Exemplo de como a linha será lida</p>
      <div role="status" className="space-y-1">
        {values.date && !date && <p>Não reconhecemos a data nesta coluna. Escolha outra.</p>}
        {hasAmount && !amount && (
          <p>
            {values.kind === "one"
              ? "Não reconhecemos o valor nesta coluna. Escolha outra."
              : "Não reconhecemos o valor nestas colunas. Escolha outras."}
          </p>
        )}
        {date && amount && values.description ? (
          <p className="wrap-anywhere tabular-nums">
            {shownDate(date)} · {description.length > 80 ? `${description.slice(0, 80)}…` : description} ·{" "}
            <Money cents={Math.abs(amount)} sign={amount > 0 ? "+" : "−"} />
          </p>
        ) : (
          !(values.date && values.description && hasAmount) && (
            <p className="text-muted-foreground">Escolha as colunas para ver o exemplo.</p>
          )
        )}
      </div>
    </div>
  );
}
