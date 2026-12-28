"use client";

import { useRef, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { categoryLabels, cityText } from "../../shared/text";
import { cityValue, sortLabels, type CatalogueAddress, type Filters } from "../use-catalogue-address";

type Props = { address: CatalogueAddress };
type Change = (next: Partial<Filters>) => void;

export function CityField({ address: { cities, city, changeCity, isListed } }: Props) {
  const options = cities.data?.cities ?? [];
  return (
    <FormField label="Cidade">
      {(control) => (
        <NativeSelect
          {...control}
          value={city && isListed ? cityValue(city) : ""}
          onChange={(event) => {
            const chosen = options.find((option) => cityValue(option) === event.target.value);
            if (chosen) void changeCity(chosen);
          }}
        >
          {!isListed && (
            <NativeSelectOption value="" disabled>
              Escolha a cidade
            </NativeSelectOption>
          )}
          {options.map((option) => (
            <NativeSelectOption key={cityValue(option)} value={cityValue(option)}>
              {cityText(option)}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

function Choice<Option extends string>({
  label,
  all,
  value,
  options,
  onChange,
}: {
  label: string;
  all: string;
  value: Option | null;
  options: (readonly [Option, string])[];
  onChange: (value: Option | null) => void;
}) {
  return (
    <FormField label={label}>
      {(control) => (
        <NativeSelect
          {...control}
          value={value ?? ""}
          onChange={(event) => onChange(options.find(([option]) => option === event.target.value)?.[0] ?? null)}
        >
          <NativeSelectOption value="">{all}</NativeSelectOption>
          {options.map(([option, name]) => (
            <NativeSelectOption key={option} value={option}>
              {name}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

export function CategoryField({ address, value, onChange }: Props & { value: Filters["tipo"]; onChange: Change }) {
  // The chosen one is there also while the ones of the city do not come.
  const categories = address.options.data?.categories ?? (value ? [value] : []);
  return (
    <Choice
      label="Tipo"
      all="Todos"
      value={value}
      options={categories.map((category) => [category, categoryLabels[category]])}
      onChange={(tipo) => onChange({ tipo })}
    />
  );
}

function DistrictField({ address, value, onChange }: Props & { value: string | null; onChange: Change }) {
  const districts = address.options.data?.districts ?? (value ? [value] : []);
  return (
    <Choice
      label="Bairro"
      all="Todos"
      value={value}
      options={districts.map((district) => [district, district])}
      onChange={(bairro) => onChange({ bairro })}
    />
  );
}

export function CountField({ label, value, onChange }: { label: string; value: number | null; onChange: (value: number | null) => void }) {
  return (
    <Choice
      label={label}
      all="Qualquer"
      value={value === null ? null : String(value)}
      options={["1", "2", "3", "4"].map((count) => [count, `${count} ou mais`])}
      onChange={(count) => onChange(count === null ? null : Number(count))}
    />
  );
}

type Prices = { from: string; to: string };
const asText = (reais: number | null) => (reais === null ? "" : formatMoney(reais * 100));
const pricesOf = ({ de, ate }: Pick<Filters, "de" | "ate">): Prices => ({ from: asText(de), to: asText(ate) });

function readPrices({ from, to }: Prices) {
  const [de, ate] = [from, to].map((text) => {
    const cents = text.trim() ? parseMoney(text) : null;
    return typeof cents === "number" ? Math.trunc(cents / 100) : cents;
  });
  const isBackwards = typeof de === "number" && typeof ate === "number" && ate < de;
  return {
    range: de === undefined || ate === undefined || isBackwards ? undefined : { de, ate },
    fromError: de === undefined ? invalidMoney : undefined,
    toError: ate === undefined ? invalidMoney : isBackwards ? "O valor final não pode ser menor que o inicial." : undefined,
  };
}

function PriceFields({
  prices,
  onChange,
  onDone,
  fromRef,
  toRef,
}: {
  prices: Prices;
  onChange: (prices: Prices) => void;
  onDone?: () => void;
  fromRef?: React.Ref<HTMLInputElement>;
  toRef?: React.Ref<HTMLInputElement>;
}) {
  const { fromError, toError } = readPrices(prices);
  const done = {
    "data-price": true,
    // From one price to the other nothing is asked: the two are one filter.
    onBlur: ({ relatedTarget }: React.FocusEvent) => {
      if (!relatedTarget?.matches("[data-price]")) onDone?.();
    },
    onKeyDown: (event: React.KeyboardEvent) => {
      if (event.key === "Enter") onDone?.();
    },
  };
  return (
    <>
      <FormField label="Preço de" error={fromError}>
        {(control) => (
          <MoneyField
            {...control}
            {...done}
            ref={fromRef}
            value={prices.from}
            onChange={(event) => onChange({ ...prices, from: event.target.value })}
          />
        )}
      </FormField>
      <FormField label="até" error={toError}>
        {(control) => (
          <MoneyField
            {...control}
            {...done}
            ref={toRef}
            value={prices.to}
            onChange={(event) => onChange({ ...prices, to: event.target.value })}
          />
        )}
      </FormField>
    </>
  );
}

// Asks when the field is left, or with Enter, and never at each number: every list that is read counts in the day.
export function PriceFilter({ filters: { de, ate }, change }: { filters: Filters; change: Change }) {
  const applied = `${de} ${ate}`;
  const [shown, setShown] = useState(applied);
  const [prices, setPrices] = useState(() => pricesOf({ de, ate }));
  if (applied !== shown) {
    setShown(applied);
    setPrices(pricesOf({ de, ate }));
  }
  const { range } = readPrices(prices);
  return (
    <PriceFields
      prices={prices}
      onChange={setPrices}
      onDone={() => {
        if (range && `${range.de} ${range.ate}` !== applied) change(range);
      }}
    />
  );
}

export function SortField({ address: { change, filters, ordem } }: Props) {
  const canSortByArea = filters.tipo !== null;
  return (
    <FormField label="Ordenar" help={canSortByArea ? undefined : "Escolha um tipo para ordenar por área."}>
      {(control) => (
        <NativeSelect
          {...control}
          value={ordem}
          onChange={(event) => {
            const next = (Object.keys(sortLabels) as (keyof typeof sortLabels)[]).find((sort) => sort === event.target.value);
            void change({ ordem: next === "newest" ? null : next });
          }}
        >
          {Object.entries(sortLabels).map(([sort, name]) => (
            <NativeSelectOption key={sort} value={sort} disabled={sort === "area_desc" && !canSortByArea}>
              {name}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

// Everything is chosen first and asked for once: each list that is read counts in the day.
export function AllFilters({ address, onDone }: Props & { onDone: () => void }) {
  const [draft, setDraft] = useState(address.filters);
  const [prices, setPrices] = useState(() => pricesOf(address.filters));
  const fromRef = useRef<HTMLInputElement>(null);
  const toRef = useRef<HTMLInputElement>(null);
  const change: Change = (next) => setDraft((last) => ({ ...last, ...next }));
  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        const { fromError, range } = readPrices(prices);
        if (!range) return (fromError ? fromRef : toRef).current?.focus();
        void address.change({ ...draft, ...range });
        onDone();
      }}
    >
      <CategoryField address={address} value={draft.tipo} onChange={change} />
      <DistrictField address={address} value={draft.bairro} onChange={change} />
      <PriceFields prices={prices} onChange={setPrices} fromRef={fromRef} toRef={toRef} />
      <CountField label="Quartos" value={draft.quartos} onChange={(quartos) => change({ quartos })} />
      <CountField label="Vagas" value={draft.vagas} onChange={(vagas) => change({ vagas })} />
      <div className="flex flex-col gap-2">
        <Button type="submit" className="h-11">
          Ver resultados
        </Button>
        <Button
          type="button"
          variant="outline"
          className="h-11"
          onClick={() => {
            void address.clear();
            onDone();
          }}
        >
          Limpar filtros
        </Button>
      </div>
    </form>
  );
}
