"use client";

import { useEffect, useEffectEvent, useImperativeHandle, useRef, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { LoadFailure } from "@/components/shared/load-failure";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import type { useCaptors, usePlaces } from "../../shared/api/use-properties";
import { keysOf } from "../../shared/options";
import { cityValue, nobody, type City } from "./address-parts";

export const optionsOf = <Option extends string>(labels: Record<Option, string>) =>
  keysOf(labels).map((option) => [option, labels[option]] as const);

export function PlaceChoices({
  places,
  cidade,
  bairro,
  onChange,
}: {
  places: ReturnType<typeof usePlaces>;
  cidade: City | null;
  bairro: string | null;
  onChange: (place: { cidade?: City | null; bairro: string | null }) => void;
}) {
  const cityRef = useRef<HTMLSelectElement>(null);
  const cities = places.data ?? [];
  const inCity = cities.find((place) => cidade && cityValue(place) === cityValue(cidade));
  const repeated = (city: string) => cities.filter((place) => place.city === city).length > 1;
  return (
    <>
      <Choice
        ref={cityRef}
        label="Cidade"
        all="Todas"
        value={cidade && cityValue(cidade)}
        failed={places.isError}
        options={cities.map((place) => [
          cityValue(place),
          repeated(place.city) ? `${place.city} (${place.state})` : place.city,
        ])}
        onChange={(chosen) => {
          const place = cities.find((option) => cityValue(option) === chosen);
          onChange({ cidade: place ? { city: place.city, state: place.state } : null, bairro: null });
        }}
      />
      {places.isLoadingError && (
        <LoadFailure
          retrying={places.isFetching}
          onRetry={() =>
            void places.refetch().then(({ isSuccess }) => {
              if (isSuccess) cityRef.current?.focus();
            })
          }
        >
          Não foi possível carregar as cidades.
        </LoadFailure>
      )}
      <Choice
        label="Bairro"
        all="Todos"
        value={bairro}
        failed={places.isError}
        options={inCity?.districts.map((district) => [district, district]) ?? []}
        disabled={!cidade}
        help={cidade ? undefined : "Escolha a cidade antes."}
        onChange={(chosen) => onChange({ bairro: chosen })}
      />
    </>
  );
}

export function CaptorChoice({
  captors: { data, isError, isFetching, isLoadingError, refetch },
  canBeNobody,
  value,
  onChange,
}: {
  captors: ReturnType<typeof useCaptors>;
  canBeNobody: boolean;
  value: string | null;
  onChange: (captor: string | null) => void;
}) {
  const ref = useRef<HTMLSelectElement>(null);
  return (
    <>
      <Choice
        ref={ref}
        label="Captador"
        all="Todos"
        value={value}
        failed={isError}
        options={[
          ...(canBeNobody ? [[nobody, "Sem captador"] as const] : []),
          ...(data?.map(({ member_id, name }) => [member_id, name] as const) ?? []),
        ]}
        onChange={onChange}
      />
      {isLoadingError && (
        <LoadFailure
          retrying={isFetching}
          onRetry={() =>
            void refetch().then(({ isSuccess }) => {
              if (isSuccess) ref.current?.focus();
            })
          }
        >
          Não foi possível carregar os captadores.
        </LoadFailure>
      )}
    </>
  );
}

// Applies what was typed without waiting. False when it is not a range: the field with the mistake takes the focus.
export type PriceRangeHandle = { apply: () => boolean };

type Range = { de: number | null; ate: number | null };

const asText = (cents: number | null) => (cents === null ? "" : formatMoney(cents));

export function PriceRange({
  de,
  ate,
  disabled = false,
  help,
  onChange,
  ref,
}: Range & { disabled?: boolean; help?: string; onChange: (range: Range) => void; ref: React.Ref<PriceRangeHandle> }) {
  const fromRef = useRef<HTMLInputElement>(null);
  const toRef = useRef<HTMLInputElement>(null);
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
  function applyWanted() {
    if (!wanted || !wantedKey) return;
    // Before the address answers, so that a value still being typed is not written over.
    setShown(wantedKey);
    onChange(wanted);
  }
  const applyLater = useEffectEvent(applyWanted);

  useEffect(() => {
    if (!wantedKey || wantedKey === applied) return;
    const timer = setTimeout(() => applyLater(), 300);
    return () => clearTimeout(timer);
  }, [applied, wantedKey]);

  useImperativeHandle(ref, () => ({
    apply() {
      if (!wanted) {
        (first === undefined ? fromRef : toRef).current?.focus();
        return false;
      }
      if (wantedKey !== applied) applyWanted();
      return true;
    },
  }));

  return (
    <>
      <FormField label="Preço de" error={first === undefined && invalidMoney}>
        {(control) => (
          <MoneyField {...control} ref={fromRef} value={from} disabled={disabled} onChange={(event) => setFrom(event.target.value)} />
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
          <MoneyField {...control} ref={toRef} value={to} disabled={disabled} onChange={(event) => setTo(event.target.value)} />
        )}
      </FormField>
    </>
  );
}

export function Choice<Option extends string>({
  ref,
  label,
  all,
  value,
  options,
  help,
  disabled,
  failed = false,
  onChange,
}: {
  ref?: React.Ref<HTMLSelectElement>;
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
          ref={ref}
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
