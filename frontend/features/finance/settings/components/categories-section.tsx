"use client";

import { useId, useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown } from "lucide-react";
import { cn } from "cn";
import { useForm, useWatch } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { OptionSelect } from "@/components/shared/option-select";
import { useMediaQuery } from "@/lib/use-media-query";
import { entryGroups, type EntryGroup } from "../../shared/amounts";
import type { Book } from "../../shared/api/use-books";
import { useCatalog, type Catalog, type Category, type Subcategory } from "../../shared/api/use-catalog";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { removeCategory, removeSubcategory, saveCategory, saveSubcategory } from "../api/records";
import { categorySchema, hasRisk, subcategorySchema, type Risk } from "../schemas/settings";
import { ExternalReference } from "../../shared/components/external-reference";
import { removalOf } from "./removal";
import { NewButton, Row, RowButton, Rows, RowsSkeleton } from "../../shared/components/rows";
import { TextField } from "../../shared/components/text-field";

const risks: Record<Risk, string> = { high: "Alto", medium: "Médio", low: "Baixo" };
const riskOptions = Object.entries(risks).map(([value, label]) => ({ value, label }));
const groupIds = Object.keys(entryGroups) as EntryGroup[];
const groupOptions = groupIds.map((value) => ({ value, label: entryGroups[value].label }));

const allCategories = "all";
const allCategoriesLabel = "Todas as categorias";

const riskHelp: Partial<Record<EntryGroup | "", string>> = {
  investment: "Os de baixo risco formam a sua reserva.",
  redemption: "Use o mesmo risco do investimento. O resgate diminui o total desse risco.",
};

type Props = { book: Book; headingRef: HeadingRef };

export function CategoriesSection({ book, headingRef }: Props) {
  return (
    <FinanceBlock
      query={useCatalog(book.id)}
      errorText="Não foi possível carregar os ajustes."
      skeleton={<RowsSkeleton />}
    >
      {(catalog) => <CategoryGroups key={book.id} book={book} catalog={catalog} headingRef={headingRef} />}
    </FinanceBlock>
  );
}

function CategoryGroups({ book, catalog, headingRef }: Props & { catalog: Catalog }) {
  const { categories, subcategories, ids_with_entries } = catalog;
  const sheet = { description: `Livro: ${bookLabel(book)}`, headingRef };

  const subcategoryRow = (subcategory: Subcategory) => (
    <RecordSheet {...sheet} trigger={<RowButton>{subcategory.name}</RowButton>} title={subcategory.name} noticeName="Subcategoria">
      {(close) => (
        <SubcategoryForm
          book={book}
          subcategory={subcategory}
          categories={categories}
          used={ids_with_entries.includes(subcategory.id)}
          headingRef={headingRef}
          onClose={close}
        />
      )}
    </RecordSheet>
  );
  const ofAll = subcategories.filter(({ category }) => !category);

  return (
    <div className="space-y-6">
      <div className="flex flex-col gap-2 md:flex-row">
        <RecordSheet {...sheet} trigger={<NewButton>Nova categoria</NewButton>} title="Nova categoria">
          {(close) => <CategoryForm book={book} headingRef={headingRef} onClose={close} />}
        </RecordSheet>
        <RecordSheet {...sheet} trigger={<NewButton variant="outline">Nova subcategoria</NewButton>} title="Nova subcategoria">
          {(close) => (
            <SubcategoryForm book={book} categories={categories} headingRef={headingRef} onClose={close} />
          )}
        </RecordSheet>
      </div>
      {groupIds.map((group) => {
        const inGroup = categories.filter((category) => category.group === group);
        const records = subcategories.filter(({ category }) => inGroup.some(({ id }) => id === category));
        return (
          <Group
            key={group}
            title={entryGroups[group].label}
            count={inGroup.length}
            size={inGroup.length + records.length}
            startsOpen={group === "expense"}
          >
            {inGroup.length === 0 && (
              <p className="text-sm text-muted-foreground">Nenhuma categoria neste grupo.</p>
            )}
            {inGroup.length > 0 && (
              <Rows>
                {inGroup.map((category) => {
                  const own = subcategories.filter((subcategory) => subcategory.category === category.id);
                  return (
                    <Row
                      key={category.id}
                      details={category.risk ? `Risco ${risks[category.risk].toLowerCase()}` : undefined}
                      name={
                        <RecordSheet {...sheet} trigger={<RowButton>{category.name}</RowButton>} title={category.name} noticeName="Categoria">
                          {(close) => (
                            <CategoryForm
                              book={book}
                              category={category}
                              used={ids_with_entries.includes(category.id)}
                              headingRef={headingRef}
                              onClose={close}
                            />
                          )}
                        </RecordSheet>
                      }
                    >
                      {own.length > 0 && (
                        <ul aria-label={`Subcategorias de ${category.name}`} className="border-l pl-4">
                          {own.map((subcategory) => (
                            <li key={subcategory.id}>{subcategoryRow(subcategory)}</li>
                          ))}
                        </ul>
                      )}
                    </Row>
                  );
                })}
              </Rows>
            )}
          </Group>
        );
      })}
      <div className="space-y-2">
        <h3 className="text-sm font-semibold">Subcategorias para todas as categorias</h3>
        {ofAll.length === 0 && <p className="text-sm text-muted-foreground">Nenhuma subcategoria.</p>}
        {ofAll.length > 0 && (
          <Rows>
            {ofAll.map((subcategory) => (
              <Row key={subcategory.id} name={subcategoryRow(subcategory)} />
            ))}
          </Rows>
        )}
      </div>
    </div>
  );
}

function Group({
  title,
  count,
  size,
  startsOpen,
  children,
}: {
  title: string;
  count: number;
  size: number;
  startsOpen: boolean;
  children: React.ReactNode;
}) {
  const id = useId();
  const wide = useMediaQuery("(min-width: 768px)");
  const [open, setOpen] = useState(startsOpen);
  const [lastSize, setLastSize] = useState(size);
  if (size !== lastSize) {
    setLastSize(size);
    if (size > lastSize) setOpen(true);
  }
  return (
    <div className="space-y-2">
      <h3 className="text-sm font-semibold">
        {wide && title}
        {!wide && (
          <button
            type="button"
            aria-expanded={open}
            aria-controls={id}
            onClick={() => setOpen(!open)}
            className="flex min-h-11 w-full items-center justify-between rounded-md text-left text-base"
          >
            {title} ({count})
            <ChevronDown className={cn("size-5 text-muted-foreground", open && "rotate-180")} aria-hidden />
          </button>
        )}
      </h3>
      <div id={id} hidden={!wide && !open}>
        {children}
      </div>
    </div>
  );
}

function CategoryForm({
  book,
  category,
  used = false,
  headingRef,
  onClose,
}: Props & { category?: Category; used?: boolean; onClose: () => void }) {
  const [opened] = useState(category);
  const defaultValues: { name: string; group: EntryGroup | ""; risk: Risk | "" } = {
    name: opened?.name ?? "",
    group: opened?.group ?? "",
    risk: opened?.risk ?? "",
  };
  const form = useForm({ resolver: zodResolver(categorySchema), defaultValues });
  const group = useWatch({ control: form.control, name: "group" });
  const { errors } = form.formState;
  return (
    <RecordForm
      form={form}
      recordId={opened?.id}
      onSave={({ name, group, risk }) =>
        saveCategory(book.id, opened, { name, group, risk: hasRisk(group) && risk ? risk : null })
      }
      done="Categoria salva."
      removal={
        opened &&
        removalOf({
          name: opened.name,
          used,
          feminine: true,
          done: "Categoria excluída.",
          run: () => removeCategory(book.id, opened.id),
        })
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      <TextField form={form} name="name" label="Nome" />
      {opened && used && (
        <div className="space-y-1 text-sm">
          <p>
            <span className="font-semibold">Grupo:</span> {entryGroups[opened.group].label}
          </p>
          {opened.risk && (
            <p>
              <span className="font-semibold">Risco:</span> {risks[opened.risk]}
            </p>
          )}
          <p className="text-muted-foreground">
            Esta categoria tem lançamentos. O grupo e o risco não mudam, porque alterariam os totais passados.
          </p>
        </div>
      )}
      {!used && (
        <FormField label="Grupo" error={errors.group?.message}>
          {(control) => <OptionSelect {...control} {...form.register("group")} options={groupOptions} />}
        </FormField>
      )}
      {!used && hasRisk(group) && (
        <FormField label="Risco" help={riskHelp[group]} error={errors.risk?.message}>
          {(control) => <OptionSelect {...control} {...form.register("risk")} options={riskOptions} />}
        </FormField>
      )}
      <ExternalReference text={opened?.external_reference} />
    </RecordForm>
  );
}

function SubcategoryForm({
  book,
  subcategory,
  categories,
  used = false,
  headingRef,
  onClose,
}: Props & { subcategory?: Subcategory; categories: Category[]; used?: boolean; onClose: () => void }) {
  const [opened] = useState(subcategory);
  const form = useForm({
    resolver: zodResolver(subcategorySchema),
    defaultValues: { name: opened?.name ?? "", category: opened ? (opened.category ?? allCategories) : "" },
  });
  return (
    <RecordForm
      form={form}
      recordId={opened?.id}
      onSave={({ name, category }) =>
        saveSubcategory(book.id, opened, { name, category: category === allCategories ? null : category })
      }
      done="Subcategoria salva."
      removal={
        opened &&
        removalOf({
          name: opened.name,
          used,
          feminine: true,
          done: "Subcategoria excluída.",
          run: () => removeSubcategory(book.id, opened.id),
        })
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      <TextField form={form} name="name" label="Nome" />
      {opened && (
        <div className="space-y-1 text-sm">
          <p className="wrap-anywhere">
            <span className="font-semibold">Categoria:</span>{" "}
            {categories.find(({ id }) => id === opened.category)?.name ?? allCategoriesLabel}
          </p>
          <p className="text-muted-foreground">
            A subcategoria não muda de categoria. Para isso, exclua esta e crie outra.
          </p>
        </div>
      )}
      {!opened && (
        <FormField label="Categoria" error={form.formState.errors.category?.message}>
          {(control) => (
            <OptionSelect
              {...control}
              {...form.register("category")}
              options={[
                { value: allCategories, label: allCategoriesLabel },
                ...categories.map(({ id, name }) => ({ value: id, label: name })),
              ]}
            />
          )}
        </FormField>
      )}
    </RecordForm>
  );
}
