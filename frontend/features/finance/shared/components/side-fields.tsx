"use client";

import { useEffect, useEffectEvent } from "react";
import { useQueries } from "@tanstack/react-query";
import { useWatch, type UseFormReturn } from "react-hook-form";
import { NativeSelectOption } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import type { EntryGroup } from "../amounts";
import type { Entry } from "../api/entry-invoice";
import { catalogQuery, useCatalog, type Catalog } from "../api/use-catalog";
import { CategoriesFailure } from "./categories-failure";
import { BlockSkeleton } from "./finance-block";
import { optionsOf, SelectField } from "./select-field";
import { subcategoriesOf, withCurrent } from "../options";
import { parts, type Part, type TransferInput, type TransferOutput } from "../schemas/transfer";
import { CategoryChoices } from "./choices";

export type TransferFormReturn = UseFormReturn<TransferInput, unknown, TransferOutput>;

export const senderGroups: EntryGroup[] = ["withdrawal", "expense"];
export const receiverGroups: EntryGroup[] = ["contribution", "income"];

type Props = {
  form: TransferFormReturn;
  part: Part;
  groups: EntryGroup[];
  categoryLabel: string;
  categoryHelp?: string;
  accountLabel?: string;
  withSubcategory?: boolean;
  suggestion?: string;
  hideSuggested?: boolean;
  current?: Entry;
};

export function SideFields({ bookId, ...props }: Props & { bookId: string }) {
  const query = useCatalog(bookId);
  if (query.data) return <SideChoices {...props} catalog={query.data} />;
  if (query.isPending) {
    return (
      <BlockSkeleton>
        <Skeleton className="h-16 w-full" />
      </BlockSkeleton>
    );
  }
  return <CategoriesFailure control={props.form.control} query={query} />;
}

// The categories that `SideFields` is still reading, for `arriving` of `RecordForm`.
export function useCategoriesArriving(books: Partial<Record<Part, string | undefined>>) {
  const ids = [...new Set(Object.values(books).filter((id) => id !== undefined))];
  const catalogs = useQueries({ queries: ids.map((id) => catalogQuery(id)) });
  const pending = ids.filter((_, index) => catalogs[index].isPending);
  return parts.filter((part) => pending.includes(books[part] ?? "")).map((part) => `${part}_category` as const);
}

function SideChoices({
  form,
  part,
  groups,
  categoryLabel,
  categoryHelp,
  accountLabel,
  withSubcategory = false,
  suggestion,
  hideSuggested = false,
  current,
  catalog,
}: Props & { catalog: Catalog }) {
  const [categoryName, subcategoryName, accountName] = [
    `${part}_category`,
    `${part}_subcategory`,
    `${part}_account`,
  ] as const;
  const suggested = catalog.categories.find(({ name, group }) => name === suggestion && groups.includes(group));
  const suggest = useEffectEvent(() => {
    if (!suggested || form.getValues(categoryName)) return;
    form.register(categoryName);
    form.resetField(categoryName, { defaultValue: suggested.id });
  });
  useEffect(() => suggest(), []);

  const chosen = useWatch({ control: form.control, name: categoryName });
  const subcategories = withCurrent(
    chosen ? subcategoriesOf(catalog, chosen) : [],
    chosen === current?.category.id ? current?.subcategory : undefined,
  );
  const isListed = catalog.categories.some(({ id }) => id === current?.category.id);
  const categories =
    current && !isListed
      ? [...catalog.categories, { ...current.category, group: current.group, version: 0 }]
      : catalog.categories;
  const accounts = withCurrent(catalog.accounts, current?.account);
  const showsCategory = !hideSuggested || !suggested || form.formState.errors[categoryName];

  return (
    <>
      {showsCategory && (
        <SelectField
          form={form}
          name={categoryName}
          label={categoryLabel}
          help={categoryHelp}
          onChange={(category) => {
            const fits = subcategoriesOf(catalog, category).some(({ id }) => id === form.getValues(subcategoryName));
            if (!fits) form.setValue(subcategoryName, "", { shouldDirty: true });
          }}
        >
          <NativeSelectOption value="">Escolha uma categoria</NativeSelectOption>
          <CategoryChoices categories={categories} groups={groups} />
        </SelectField>
      )}
      {withSubcategory && subcategories.length > 0 && (
        <SelectField
          form={form}
          name={subcategoryName}
          label="Subcategoria (opcional)"
          options={optionsOf(subcategories)}
          emptyLabel="Nenhuma"
        />
      )}
      {accountLabel && accounts.length > 0 && (
        <SelectField
          form={form}
          name={accountName}
          label={accountLabel}
          options={optionsOf(accounts)}
          emptyLabel="Não informar"
        />
      )}
    </>
  );
}
