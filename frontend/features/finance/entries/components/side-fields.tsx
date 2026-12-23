"use client";

import { useEffect, useEffectEvent } from "react";
import { useWatch, type UseFormReturn } from "react-hook-form";
import { ErrorState } from "@/components/shared/error-state";
import { NativeSelectOption } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import type { EntryGroup } from "../../shared/amounts";
import type { Entry } from "../../shared/api/entry-invoice";
import { useCatalog, type Catalog } from "../../shared/api/use-catalog";
import { BlockSkeleton } from "../../shared/components/finance-block";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { subcategoriesOf, withCurrent } from "../options";
import type { Part, TransferInput, TransferOutput } from "../schemas/transfer";
import { CategoryChoices } from "../../shared/components/choices";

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
  return (
    <ErrorState
      description="Não foi possível carregar as categorias deste livro."
      retrying={query.isFetching}
      onRetry={() => void query.refetch()}
    />
  );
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
