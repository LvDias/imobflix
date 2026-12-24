"use client";

import { useEffect, useEffectEvent, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { CategorySelect } from "../../shared/components/category-select";
import { categoryLabels, keysOf, priceKindLabels, statuses, type PriceKind } from "../../shared/options";
import { cityValue, isPriceSort, sortLabels, statusLabels, type PropertyAddress } from "./use-property-address";

type Props = { address: PropertyAddress };

const optionsOf = <Option extends string>(labels: Record<Option, string>) =>
  keysOf(labels).map((option) => [option, labels[option]] as const);

export function PurposeFilter({ address: { values, change } }: Props) {
  function choose(finalidade: PriceKind | null) {
    // A sale price makes no sense as a rent.
    void change({ finalidade, de: null, ate: null, ...(!finalidade && isPriceSort(values.ordem) && { ordem: null }) });
  }
  return <Choice label="Finalidade" all="Todas" value={values.finalidade} options={optionsOf(priceKindLabels)} onChange={choose} />;
}

export function StatusFilter({ address: { values, change } }: Props) {
  const options = [...keysOf(statuses), "all" as const].map((status) => [status, statusLabels[status]] as const);
  return (
    <Choice
      label="Situação"
      all="No mercado"
      value={values.situacao}
      options={options}
      onChange={(situacao) => void change({ situacao })}
    />
  );
}

export function SortChoice({ address: { values, change } }: Props) {
  const sorts = optionsOf(sortLabels).filter(([sort]) => values.finalidade || !isPriceSort(sort));
  return (
    <FormField label="Ordenar">
      {(control) => (
        <NativeSelect
          {...control}
          value={values.ordem}
          onChange={(event) => void change({ ordem: sorts.find(([sort]) => sort === event.target.value)?.[0] ?? null })}
        >
          {sorts.map(([sort, name]) => (
            <NativeSelectOption key={sort} value={sort}>
              {name}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

export function AllFilters({ address }: Props) {
  const { change, places, values } = address;
  const cities = places.data ?? [];
  const inCity = cities.find((place) => values.cidade && cityValue(place) === cityValue(values.cidade));
  const repeated = (city: string) => cities.filter((place) => place.city === city).length > 1;
  return (
    <>
      <PurposeFilter address={address} />
      <StatusFilter address={address} />
      <FormField label="Categoria">
        {(control) => (
          <CategorySelect
            {...control}
            empty="Todas"
            value={values.categoria ?? ""}
            onChange={(event) =>
              void change({ categoria: keysOf(categoryLabels).find((category) => category === event.target.value) ?? null })
            }
          />
        )}
      </FormField>
      <Choice
        label="Cidade"
        all="Todas"
        value={values.cidade && cityValue(values.cidade)}
        failed={places.isError}
        options={cities.map((place) => [
          cityValue(place),
          repeated(place.city) ? `${place.city} (${place.state})` : place.city,
        ])}
        onChange={(chosen) => {
          const place = cities.find((option) => cityValue(option) === chosen);
          void change({ cidade: place ? { city: place.city, state: place.state } : null, bairro: null });
        }}
      />
      <Choice
        label="Bairro"
        all="Todos"
        value={values.bairro}
        failed={places.isError}
        options={inCity?.districts.map((district) => [district, district]) ?? []}
        disabled={!values.cidade}
        help={values.cidade ? undefined : "Escolha a cidade antes."}
        onChange={(bairro) => void change({ bairro })}
      />
      <PriceRange key={values.finalidade} address={address} />
      <Choice
        label="Quartos"
        all="Qualquer"
        value={values.quartos === null ? null : String(values.quartos)}
        options={["1", "2", "3", "4", "5"].map((count) => [count, `${count} ou mais`])}
        onChange={(count) => void change({ quartos: count === null ? null : Number(count) })}
      />
    </>
  );
}

const asText = (cents: number | null) => (cents === null ? "" : formatMoney(cents));

function PriceRange({ address: { change, values } }: Props) {
  const { ate, de, finalidade } = values;
  const applied = `${de} ${ate}`;
  const [shown, setShown] = useState(applied);
  const [from, setFrom] = useState(asText(de));
  const [to, setTo] = useState(asText(ate));
  if (applied !== shown) {
    setShown(applied);
    setFrom(asText(de));
    setTo(asText(ate));
  }
  const [first, last] = [from, to].map((text) => (text.trim() ? parseMoney(text) : null));
  const isBackwards = typeof first === "number" && typeof last === "number" && last < first;
  const wanted = first === undefined || last === undefined || isBackwards ? undefined : { de: first, ate: last };
  const wantedKey = wanted && `${wanted.de} ${wanted.ate}`;
  const apply = useEffectEvent(() => {
    if (!wanted || !wantedKey) return;
    // Before the address answers, so that a value still being typed is not written over.
    setShown(wantedKey);
    void change(wanted);
  });

  useEffect(() => {
    if (!wantedKey || wantedKey === applied) return;
    const timer = setTimeout(() => apply(), 300);
    return () => clearTimeout(timer);
  }, [applied, wantedKey]);

  const help = finalidade ? undefined : "Escolha Venda ou Locação para filtrar por preço.";
  return (
    <>
      <FormField label="Preço de" error={first === undefined && invalidMoney}>
        {(control) => (
          <MoneyField {...control} value={from} disabled={!finalidade} onChange={(event) => setFrom(event.target.value)} />
        )}
      </FormField>
      <FormField
        label="até"
        help={help}
        error={
          (last === undefined && invalidMoney) ||
          (isBackwards && "O valor final não pode ser menor que o inicial.")
        }
      >
        {(control) => (
          <MoneyField {...control} value={to} disabled={!finalidade} onChange={(event) => setTo(event.target.value)} />
        )}
      </FormField>
    </>
  );
}

function Choice<Option extends string>({
  label,
  all,
  value,
  options,
  help,
  disabled,
  failed = false,
  onChange,
}: {
  label: string;
  all: string;
  value: Option | null;
  options: (readonly [Option, string])[];
  help?: string;
  disabled?: boolean;
  failed?: boolean;
  onChange: (value: Option | null) => void;
}) {
  return (
    <FormField label={label} help={help}>
      {(control) => (
        <NativeSelect
          {...control}
          disabled={disabled}
          value={value ?? ""}
          onChange={(event) => onChange(options.find(([option]) => option === event.target.value)?.[0] ?? null)}
        >
          <NativeSelectOption value="">{all}</NativeSelectOption>
          {value && !options.some(([option]) => option === value) && (
            <NativeSelectOption value={value}>{failed ? "Não carregado" : "Carregando…"}</NativeSelectOption>
          )}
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
