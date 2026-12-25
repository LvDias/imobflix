"use client";

import { useId, useState } from "react";
import { useRouter } from "next/navigation";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown } from "lucide-react";
import { cn } from "cn";
import { Controller, useForm, useWatch } from "react-hook-form";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { FieldProblem } from "@/components/shared/field-problem";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { entryGroups, type EntryGroup } from "../../shared/amounts";
import type { Book } from "../../shared/api/use-books";
import { bookKinds } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useActionId } from "../../shared/components/use-action-id";
import { createBook, startingCategories } from "../api/books";
import { newBookSchema } from "../schemas/settings";
import { TextField } from "../../shared/components/text-field";

type Kind = Book["kind"];

const kindHelp: Record<Kind, string> = {
  business:
    "Para o dinheiro do trabalho. As comissões dos seus negócios só entram aqui, mesmo que você trabalhe sem empresa aberta.",
  personal: "Para as contas da casa e da família.",
};
const kindOptions = (["business", "personal"] as const).map((kind) => ({
  value: kind,
  label: bookKinds[kind],
  description: kindHelp[kind],
}));
const firstNames: Record<Kind, string> = { business: "Empresa", personal: "Pessoal" };
const defaultValues: { kind: Kind | ""; name: string; left_out_categories: string[] } = {
  kind: "",
  name: "",
  left_out_categories: [],
};

export function NewBookForm({
  forCommissions,
  headingRef,
  onClose,
}: {
  forCommissions: boolean;
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const router = useRouter();
  const client = useQueryClient();
  const actionId = useActionId();
  const form = useForm({
    resolver: zodResolver(newBookSchema),
    defaultValues: forCommissions ? { ...defaultValues, kind: "business" as const, name: firstNames.business } : defaultValues,
  });
  const kind = useWatch({ control: form.control, name: "kind" });

  const chooseKind = (chosen: Kind) => {
    if (!form.getFieldState("name").isDirty || Object.values(firstNames).includes(form.getValues("name"))) {
      form.setValue("name", firstNames[chosen], { shouldDirty: true, shouldValidate: form.formState.isSubmitted });
    }
    form.setValue("left_out_categories", []);
  };

  return (
    <RecordForm
      form={form}
      onSave={(values) => {
        const suggested = client.getQueryData(startingCategories(values.kind).queryKey);
        const body = {
          ...values,
          left_out_categories: values.left_out_categories.filter((leftOut) =>
            suggested?.some(({ name }) => name === leftOut),
          ),
        };
        return createBook({ ...body, action_id: actionId(body) });
      }}
      done="Livro criado."
      saveLabel="Criar livro"
      headingRef={headingRef}
      onClose={onClose}
      onSaved={({ id }) => {
        const isForCommissions = forCommissions && form.getValues("kind") === "business";
        router.replace(`/financeiro${isForCommissions ? "/comissoes" : ""}?livro=${id}`);
      }}
    >
      <div className="space-y-1">
        <Controller
          control={form.control}
          name="kind"
          render={({ field: { onChange, ...props }, fieldState: { error } }) => (
            <RadioField
              {...props}
              legend="Tipo"
              options={kindOptions}
              error={error?.message}
              className="gap-0"
              onValueChange={(chosen) => {
                onChange(chosen);
                chooseKind(chosen as Kind);
              }}
            />
          )}
        />
        <p className="text-sm text-muted-foreground">Não dá para mudar o tipo depois.</p>
      </div>
      <TextField form={form} name="name" label="Nome do livro" />
      {kind && (
        <Controller
          control={form.control}
          name="left_out_categories"
          render={({ field: { value, onChange }, fieldState: { error } }) => (
            <div className="space-y-2">
              <StartingCategories kind={kind} leftOut={value} onChange={onChange} />
              {error && <FieldProblem>{error.message}</FieldProblem>}
            </div>
          )}
        />
      )}
      <p className="text-sm text-muted-foreground">
        Você pode mudar as categorias quando quiser. Só você verá este livro até liberar o acesso.
      </p>
    </RecordForm>
  );
}

function StartingCategories({
  kind,
  leftOut,
  onChange,
}: {
  kind: Kind;
  leftOut: string[];
  onChange: (leftOut: string[]) => void;
}) {
  const id = useId();
  const [open, setOpen] = useState(false);
  return (
    <FieldSet className="gap-2">
      <FieldLegend variant="label" className="mb-1">
        Categorias sugeridas
      </FieldLegend>
      <FinanceBlock
        query={useQuery(startingCategories(kind))}
        errorText="Não foi possível carregar as categorias sugeridas."
        skeleton={<Skeleton className="h-11 w-full" />}
      >
        {(categories) => (
          <>
            <Button
              type="button"
              variant="outline"
              className="h-11 w-full justify-between"
              aria-expanded={open}
              aria-controls={id}
              onClick={() => setOpen(!open)}
            >
              {open ? "Ocultar" : "Ver"} as {categories.length} categorias
              <ChevronDown className={cn("size-5", open && "rotate-180")} aria-hidden />
            </Button>
            <div id={id} hidden={!open} className="space-y-4 pt-4">
              {(Object.keys(entryGroups) as EntryGroup[]).map((group) => {
                const names = categories.filter((category) => category.group === group).map(({ name }) => name);
                if (names.length === 0) return null;
                return (
                  <FieldSet key={group} className="gap-1">
                    <FieldLegend variant="label" className="mb-1">
                      {entryGroups[group].label}
                    </FieldLegend>
                    <CheckboxList
                      options={names.map((name) => ({ id: name, label: name }))}
                      value={names.filter((name) => !leftOut.includes(name))}
                      onChange={(kept) =>
                        onChange([
                          ...leftOut.filter((name) => !names.includes(name)),
                          ...names.filter((name) => !kept.includes(name)),
                        ])
                      }
                    />
                  </FieldSet>
                );
              })}
            </div>
          </>
        )}
      </FinanceBlock>
    </FieldSet>
  );
}
