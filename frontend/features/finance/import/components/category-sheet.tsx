"use client";

import { useEffect, useId, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { NativeSelectOption } from "@/components/ui/native-select";
import type { Category } from "../../shared/api/use-catalog";
import { CategoryChoices } from "../../shared/components/choices";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { SelectField } from "../../shared/components/select-field";
import { counted, formatCount, groupsOf, withCategory, type Choices, type Direction, type ImportRow } from "../lines";

type Props = {
  ticked: ImportRow[];
  categories: Category[];
  onChange: (next: (last: Choices) => Choices) => void;
  onDefined: (text: string) => void;
};

export function CategorySheet({ headingRef, ...props }: Props & { headingRef: HeadingRef }) {
  const { length } = props.ticked;
  return (
    <RecordSheet
      trigger={
        <Button type="button" variant="outline" className="h-11 max-md:w-full md:h-9" disabled={length === 0}>
          Definir categoria
        </Button>
      }
      title="Definir categoria"
      description={
        length === 1
          ? "Vale para a linha selecionada, em todas as páginas."
          : `Vale para as ${formatCount(length)} linhas selecionadas, em todas as páginas. Se uma delas é diferente, escolha a categoria na própria linha.`
      }
      headingRef={headingRef}
    >
      {(close) => <CategoryForm {...props} onClose={close} />}
    </RecordSheet>
  );
}

const sides: { name: Direction; label: string }[] = [
  { name: "in", label: "Entradas" },
  { name: "out", label: "Saídas" },
];

function CategoryForm({ ticked, categories, onChange, onDefined, onClose }: Props & { onClose: () => void }) {
  const id = useId();
  const defined = useRef("");
  useEffect(
    () => () => {
      if (defined.current) onDefined(defined.current);
    },
    [onDefined],
  );
  const [allDefined] = useState(() => ticked.every(({ category }) => category));
  const form = useForm({ defaultValues: { in: "", out: "", onlyEmpty: !allDefined } });
  const onlyEmpty = useWatch({ control: form.control, name: "onlyEmpty" });
  const rowsOfSide = (side: Direction) =>
    ticked.filter(({ line, category }) => line.direction === side && !(onlyEmpty && category));

  const submit = (values: { in: string; out: string; onlyEmpty: boolean }) => {
    const chosen = sides.filter(({ name }) => values[name] && rowsOfSide(name).length > 0);
    if (chosen.length === 0) {
      const name = sides.find((side) => rowsOfSide(side.name).length > 0)?.name ?? "in";
      form.setError(name, { message: "Escolha uma categoria." }, { shouldFocus: true });
      return;
    }
    onChange((last) => chosen.reduce((next, { name }) => withCategory(next, rowsOfSide(name), values[name]), last));
    const total = chosen.reduce((sum, { name }) => sum + rowsOfSide(name).length, 0);
    defined.current = `Categoria definida em ${counted(total, "linha", "linhas")}.`;
    onClose();
  };

  return (
    <form noValidate method="post" className="space-y-6" onSubmit={(event) => void form.handleSubmit(submit)(event)}>
      {sides
        .filter(({ name }) => ticked.some(({ line }) => line.direction === name))
        .map(({ name, label }) => (
          <SelectField key={name} form={form} name={name} label={`${label} (${formatCount(rowsOfSide(name).length)})`}>
            <NativeSelectOption value="">Escolha</NativeSelectOption>
            <CategoryChoices categories={categories} groups={groupsOf[name]} />
          </SelectField>
        ))}
      <div className="flex items-center gap-2">
        <Controller
          control={form.control}
          name="onlyEmpty"
          render={({ field: { ref, value, onChange: change, onBlur } }) => (
            <Checkbox
              ref={ref}
              id={`${id}-empty`}
              checked={value}
              onCheckedChange={(checked) => {
                form.clearErrors();
                change(checked === true);
              }}
              onBlur={onBlur}
            />
          )}
        />
        <Label htmlFor={`${id}-empty`} className="min-h-11 font-normal">
          Só nas linhas sem categoria
        </Label>
      </div>
      <FormSheetFooter dirty={form.formState.isDirty} pending={false}>
        Definir
      </FormSheetFooter>
    </form>
  );
}
