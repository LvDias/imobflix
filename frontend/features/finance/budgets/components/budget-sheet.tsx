"use client";

import { useState } from "react";
import Link from "next/link";
import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import type { Book } from "../../shared/api/use-books";
import { useCatalog, type Category } from "../../shared/api/use-catalog";
import { bookLabel } from "../../shared/components/book-picker";
import { ExternalReference } from "../../shared/components/external-reference";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { registerBudget, removeBudget, updateBudget, type BudgetUse, type Month } from "../api/budgets";
import { budgetSchema } from "../schemas/budgets";
import { monthLabel, validityText } from "./texts";

type Props = { book: Book; month: Month; headingRef: HeadingRef };
type NewBudget = Props & { budgets: BudgetUse[]; category?: string };
type Closable = { onClose: () => void };

export function NewBudgetSheet({ trigger, ...props }: NewBudget & { trigger: React.ReactElement }) {
  return (
    <RecordSheet
      trigger={trigger}
      title="Definir meta"
      description={`Livro: ${bookLabel(props.book)}`}
      headingRef={props.headingRef}
    >
      {(close) => <NewBudgetContent {...props} onClose={close} />}
    </RecordSheet>
  );
}

function NewBudgetContent({ budgets, ...props }: NewBudget & Closable) {
  const withBudget = budgets.map(({ budget }) => budget.category_id);
  return (
    <FinanceBlock
      query={useCatalog(props.book.id)}
      errorText="Não foi possível carregar as categorias."
      skeleton={<Skeleton className="h-60 w-full" />}
    >
      {({ categories }) => (
        <NewBudgetForm
          {...props}
          categories={categories.filter(({ id, group }) => group === "expense" && !withBudget.includes(id))}
        />
      )}
    </FinanceBlock>
  );
}

function NewBudgetForm({
  book,
  month,
  headingRef,
  categories,
  category = "",
  onClose,
}: Props & Closable & { categories: Category[]; category?: string }) {
  const { href } = useFinanceAddress();
  const [opened] = useState({ month, categories });
  const form = useForm({ resolver: zodResolver(budgetSchema), defaultValues: { category, amount: "" } });
  const { errors } = form.formState;

  if (opened.categories.length === 0) {
    return (
      <p className="text-sm">
        Não há categoria de gasto sem meta em {monthLabel(opened.month)}.{" "}
        <Link href={href("/financeiro/ajustes", { secao: "categorias" })} className="text-primary underline">
          Ir para categorias
        </Link>
      </p>
    );
  }
  return (
    <RecordForm
      form={form}
      onSave={(values) => registerBudget(book.id, { ...values, ...opened.month })}
      done="Meta salva."
      headingRef={headingRef}
      onClose={onClose}
    >
      <FormField label="Categoria" error={errors.category?.message}>
        {(control) => (
          <NativeSelect {...control} {...form.register("category")}>
            <NativeSelectOption value="">Escolha uma categoria</NativeSelectOption>
            {opened.categories.map(({ id, name }) => (
              <NativeSelectOption key={id} value={id}>
                {name}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      <FormField
        label="Limite por mês, em reais"
        help={`${validityText(opened.month)} Uma meta já definida para um mês seguinte continua valendo.`}
        error={errors.amount?.message}
      >
        {(control) => <MoneyField {...control} {...form.register("amount")} />}
      </FormField>
    </RecordForm>
  );
}

export function EditBudgetSheet({ trigger, ...props }: Props & { trigger: React.ReactElement; use: BudgetUse }) {
  return (
    <RecordSheet
      trigger={trigger}
      title="Editar meta"
      description={`Livro: ${bookLabel(props.book)}`}
      headingRef={props.headingRef}
    >
      {(close) => <EditBudgetForm {...props} onClose={close} />}
    </RecordSheet>
  );
}

function EditBudgetForm({ book, month, use, headingRef, onClose }: Props & Closable & { use: BudgetUse }) {
  const [opened] = useState({ ...use, month });
  const { id, version, category_id, external_reference } = opened.budget;
  const form = useForm({
    resolver: zodResolver(budgetSchema),
    defaultValues: { category: category_id, amount: formatMoney(opened.amount) },
  });
  return (
    <RecordForm
      form={form}
      recordId={id}
      onSave={({ amount }) => updateBudget(book.id, id, { version, amount, ...opened.month })}
      done="Meta salva."
      removal={{
        label: "Remover meta",
        title: "Remover a meta?",
        description: `A categoria deixa de ser acompanhada a partir de ${monthLabel(opened.month)}. Os gastos continuam registrados.`,
        confirmLabel: "Remover meta",
        done: "Meta removida.",
        run: () => removeBudget(book.id, id, { version, ...opened.month }),
      }}
      headingRef={headingRef}
      onClose={onClose}
    >
      <div className="space-y-1 text-sm">
        <p className="font-semibold">Categoria</p>
        <p className="wrap-anywhere">{opened.spending.name}</p>
      </div>
      <FormField
        label="Limite por mês, em reais"
        help={validityText(opened.month, opened.next_change_month)}
        error={form.formState.errors.amount?.message}
      >
        {(control) => <MoneyField {...control} {...form.register("amount")} />}
      </FormField>
      <ExternalReference text={external_reference} />
    </RecordForm>
  );
}
