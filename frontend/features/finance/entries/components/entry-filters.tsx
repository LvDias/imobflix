"use client";

import { useEffect, useEffectEvent, useId, useRef, useState } from "react";
import { SlidersHorizontal } from "lucide-react";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOptGroup, NativeSelectOption } from "@/components/ui/native-select";
import { useMediaQuery } from "@/lib/use-media-query";
import { useCatalog, type Catalog } from "../../shared/api/use-catalog";
import {
  accountSource,
  cardSource,
  groupFilters,
  groupNames,
  methods,
  statusFilters,
  subcategoriesOf,
} from "../options";
import { countOf, noFilters, type EntryFilters, type FilterName } from "./use-entry-filters";
import { CategoryChoices, Choices, RecordChoices } from "../../shared/components/choices";

const inRow: FilterName[] = ["grupo", "categoria", "situacao"];
const behindButton: FilterName[] = ["subcategoria", "forma", "origem"];
const inSheet = [...inRow, ...behindButton];

type Change = (changed: Partial<EntryFilters>) => void;

export function EntryFiltersBar({
  bookId,
  filters,
  onChange,
  searchRef,
}: {
  bookId: string;
  filters: EntryFilters;
  onChange: Change;
  searchRef: React.Ref<HTMLInputElement>;
}) {
  const wide = useMediaQuery("(min-width: 768px)");
  const { data: catalog } = useCatalog(bookId);
  const search = <SearchField ref={searchRef} search={filters.busca} onSearch={(busca) => onChange({ busca })} />;
  const props = { filters, catalog, onChange };
  return wide ? <FilterRows {...props} search={search} /> : <FilterSheet {...props} search={search} />;
}

type BarProps = { filters: EntryFilters; catalog?: Catalog; onChange: Change; search: React.ReactNode };

function FilterRows({ search, ...props }: BarProps) {
  const id = useId();
  const hidden = countOf(props.filters, behindButton);
  const [open, setOpen] = useState(hidden > 0);
  return (
    <div className="space-y-3">
      <div className="grid grid-cols-[repeat(3,minmax(0,1fr))_auto] items-end gap-3 xl:grid-cols-[minmax(0,1.5fr)_repeat(3,minmax(0,1fr))_auto]">
        <div className="col-span-full xl:col-span-1">{search}</div>
        <FilterFields {...props} names={inRow} />
        <Button variant="outline" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
          <SlidersHorizontal aria-hidden />
          {hidden > 0 ? `Mais filtros (${hidden})` : "Mais filtros"}
        </Button>
      </div>
      <div id={id} hidden={!open} className="grid grid-cols-3 gap-3 [&[hidden]]:hidden">
        <FilterFields {...props} names={behindButton} />
      </div>
    </div>
  );
}

function FilterSheet({ search, filters, catalog, onChange }: BarProps) {
  const [open, setOpen] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const chosen = countOf(filters, inSheet);
  const apply = (next: EntryFilters) => {
    onChange({ ...next, busca: filters.busca });
    setOpen(false);
  };
  return (
    <div className="flex items-end gap-3 large-text:flex-wrap">
      <div className="min-w-0 flex-1 large-text:basis-full">{search}</div>
      <Button ref={buttonRef} variant="outline" className="h-11" onClick={() => setOpen(true)}>
        <SlidersHorizontal aria-hidden />
        {chosen > 0 ? `Filtros (${chosen})` : "Filtros"}
      </Button>
      <FormSheet title="Filtros" open={open} onOpenChange={setOpen} onCloseAutoFocus={() => buttonRef.current?.focus()}>
        <FilterDraft filters={filters} catalog={catalog} onApply={apply} />
      </FormSheet>
    </div>
  );
}

function FilterDraft({
  filters,
  catalog,
  onApply,
}: {
  filters: EntryFilters;
  catalog?: Catalog;
  onApply: (filters: EntryFilters) => void;
}) {
  const [draft, setDraft] = useState(filters);
  return (
    <form
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        onApply(draft);
      }}
    >
      <FilterFields
        names={inSheet}
        filters={draft}
        catalog={catalog}
        onChange={(changed) => setDraft((last) => ({ ...last, ...changed }))}
      />
      <Button type="button" variant="outline" className="h-11 w-full" onClick={() => onApply(noFilters)}>
        Limpar filtros
      </Button>
      <FormSheetFooter dirty={false} pending={false}>
        Aplicar
      </FormSheetFooter>
    </form>
  );
}

function FilterFields({
  names,
  filters,
  catalog,
  onChange,
}: {
  names: FilterName[];
  filters: EntryFilters;
  catalog?: Catalog;
  onChange: Change;
}) {
  const { categories = [], accounts = [], cards = [] } = catalog ?? {};
  const groups = groupFilters.find(({ value }) => value === filters.grupo)?.groups ?? groupNames;
  const subcategories = catalog ? subcategoriesOf(catalog, filters.categoria) : [];
  const fits = (grupo: string) => {
    const chosen = groupFilters.find(({ value }) => value === grupo)?.groups;
    const category = categories.find(({ id }) => id === filters.categoria);
    return !chosen || !category || chosen.includes(category.group);
  };
  const select = (
    name: FilterName,
    label: string,
    all: string,
    options: React.ReactNode,
    toChange: (value: string) => Partial<EntryFilters> = (value) => ({ [name]: value }),
  ) =>
    names.includes(name) && (
      <FormField label={label}>
        {(control) => (
          <NativeSelect
            {...control}
            value={filters[name]}
            onChange={(event) => onChange(toChange(event.target.value))}
          >
            <NativeSelectOption value="">{all}</NativeSelectOption>
            {options}
          </NativeSelect>
        )}
      </FormField>
    );
  const missing = (id: string, records: { id: string }[], label: string) =>
    id && !records.some((record) => record.id === id) && <NativeSelectOption value={id}>{label}</NativeSelectOption>;
  const sources = [
    ...accounts.map(({ id }) => ({ id: accountSource(id) })),
    ...cards.map(({ id }) => ({ id: cardSource(id) })),
  ];

  return (
    <>
      {select("grupo", "Grupo", "Todos", <Choices options={groupFilters} />, (grupo) => ({
        grupo,
        ...(!fits(grupo) && { categoria: "", subcategoria: "" }),
      }))}
      {select(
        "categoria",
        "Categoria",
        "Todas",
        <>
          {missing(filters.categoria, categories, "Categoria escolhida")}
          <CategoryChoices categories={categories} groups={groups} />
        </>,
        (categoria) => ({ categoria, subcategoria: "" }),
      )}
      {filters.categoria &&
        select(
          "subcategoria",
          "Subcategoria",
          "Todas",
          <>
            {missing(filters.subcategoria, subcategories, "Subcategoria escolhida")}
            <RecordChoices records={subcategories} />
          </>,
        )}
      {select("situacao", "Situação", "Todas", <Choices options={statusFilters} />)}
      {select(
        "forma",
        "Forma",
        "Todas",
        <Choices options={methods.map(({ slug, label }) => ({ value: slug, label }))} />,
      )}
      {select(
        "origem",
        "Conta ou cartão",
        "Todos",
        <>
          {missing(filters.origem, sources, "Conta ou cartão escolhido")}
          <SourceChoices accounts={accounts} cards={cards} />
        </>,
      )}
    </>
  );
}

export function SourceChoices({
  accounts,
  cards,
}: {
  accounts: { id: string; name: string }[];
  cards: { id: string; name: string }[];
}) {
  return (
    <>
      {accounts.length > 0 && (
        <NativeSelectOptGroup label="Contas bancárias">
          <RecordChoices records={accounts} toValue={accountSource} />
        </NativeSelectOptGroup>
      )}
      {cards.length > 0 && (
        <NativeSelectOptGroup label="Cartões">
          <RecordChoices records={cards} toValue={cardSource} />
        </NativeSelectOptGroup>
      )}
    </>
  );
}

function SearchField({
  search,
  onSearch,
  ref,
}: {
  search: string;
  onSearch: (text: string) => void;
  ref: React.Ref<HTMLInputElement>;
}) {
  const [typed, setTyped] = useState(search);
  const [applied, setApplied] = useState(search);
  if (search !== applied) {
    setApplied(search);
    setTyped(search);
  }
  const wanted = typed.trim();
  const apply = (text: string) => {
    setApplied(text);
    onSearch(text);
  };
  const applyLater = useEffectEvent(apply);

  useEffect(() => {
    if (wanted === applied) return;
    const timer = setTimeout(() => applyLater(wanted), 400);
    return () => clearTimeout(timer);
  }, [applied, wanted]);

  return (
    <FormField label="Buscar">
      {(control) => (
        <Input
          {...control}
          ref={ref}
          type="search"
          autoComplete="off"
          maxLength={200}
          value={typed}
          onChange={(event) => setTyped(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && wanted !== applied) apply(wanted);
          }}
        />
      )}
    </FormField>
  );
}
