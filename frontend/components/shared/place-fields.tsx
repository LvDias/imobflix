"use client";

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useController, useFormContext, useWatch } from "react-hook-form";
import { Combobox } from "@/components/shared/combobox";
import { FormField } from "@/components/shared/form-field";
import type { City } from "@/lib/cities";
import { findStates, isState, lettersOf, stateOf, states } from "@/lib/states";

type Place = { state: string; city: string };
type Cities = typeof import("@/lib/cities");

/** The form gets the code of the state. What is not a state goes as it was typed, for the schema to refuse it. */
export function StateField({ label }: { label: string }) {
  const { clearErrors, trigger } = useFormContext<Place>();
  const { field, fieldState } = useController<Place, "state">({ name: "state" });
  const [typed, setTyped] = useState<string>();
  const input = useRef<HTMLInputElement>(null);
  const value = field.value ?? "";
  const found = typed === undefined ? states : findStates(typed);
  // The whole code leaves nothing to choose.
  const options = typed !== undefined && isState(typed) ? [] : found;

  // Filled by the city while the person was already here, or chosen in the list: what is typed next takes its place.
  useLayoutEffect(() => {
    if (value && typed === undefined && document.activeElement === input.current) input.current?.select();
  }, [value, typed]);

  function change(state: string) {
    // Before the first save, the form does not check again what is typed.
    clearErrors("state");
    field.onChange(state);
  }

  return (
    <FormField label={label} error={fieldState.error?.message}>
      {(control) => (
        <Combobox
          {...control}
          ref={(element) => {
            field.ref(element);
            input.current = element;
          }}
          name={field.name}
          browse
          // A click and "SP" change the "GO" that was there.
          onClick={(event) => typed === undefined && event.currentTarget.select()}
          value={typed ?? value}
          current={value}
          options={options.map(({ code, name }) => ({ key: code, name: `${code} – ${name}` }))}
          onType={(text) => {
            setTyped(text);
            change(stateOf(text) ?? text.trim());
          }}
          onPick={({ key }) => {
            setTyped(undefined);
            change(key);
          }}
          onBlur={() => {
            field.onBlur();
            if (typed === undefined) return;
            setTyped(undefined);
            if (!typed.trim() || isState(value)) return;
            if (found.length === 1) change(found[0].code);
            else void trigger("state");
          }}
        />
      )}
    </FormField>
  );
}

/** It helps and never holds: a city that is not in the list is saved as it was written. */
// `recorded` is the state that the record already has, where the form does not ask for it.
export function CityField({ label, used = [], recorded }: { label: string; used?: City[]; recorded?: string }) {
  const { clearErrors, formState, getValues, setValue } = useFormContext<Place>();
  const { field, fieldState } = useController<Place, "city">({ name: "city" });
  const [cities, setCities] = useState<Cities>();
  const [hasTyped, setTyped] = useState(false);
  // The sheet that closes a deal asks only for what the customer lacks: a state that is not there is not of this form.
  const [asksState, setAsksState] = useState(true);
  const input = useRef<HTMLInputElement>(null);
  const value = field.value ?? "";
  const stateTyped = useWatch<Place, "state">({ name: "state" }) ?? "";
  const state = [stateTyped, recorded].find((code) => code && isState(code));
  const hasOtherState = Boolean(formState.dirtyFields.state && value);

  // The list is big, and comes only to who uses the field. Without it, this is a text field.
  const load = () => import("@/lib/cities").then((list) => (setCities(list), list), () => undefined);
  useEffect(() => {
    if (hasOtherState) void import("@/lib/cities").then(setCities, () => {});
  }, [hasOtherState]);

  const same = (one: City, other: City) => one.state === other.state && lettersOf(one.name) === lettersOf(other.name);
  // First the ones the account already wrote, as the list writes them.
  const mine = used
    .filter((city) => (!state || city.state === state) && lettersOf(city.name).includes(lettersOf(value)))
    .map((city) => cities?.citiesNamed(city.name, city.state)[0] ?? city);
  const others = cities?.findCities(value, state).filter((city) => !mine.some((one) => same(one, city))) ?? [];
  const found = [...mine.filter((city, index) => mine.findIndex((one) => same(one, city)) === index), ...others].slice(0, 20);
  const named = found.filter(({ name }) => lettersOf(name) === lettersOf(value));
  // The whole name, in the state chosen, leaves nothing to choose.
  const options = (state || !asksState) && named.some(({ name }) => name === value) ? [] : found;

  let note: string | undefined;
  if (cities && lettersOf(value) && !named.length) {
    const [elsewhere] = state ? cities.citiesNamed(value) : [];
    if (elsewhere) {
      note = recorded
        ? `${elsewhere.name} não é uma cidade do estado que está no cadastro (${state}). Confira a cidade.`
        : `${elsewhere.name} não é uma cidade do estado escolhido (${state}). Confira a cidade ou o estado.`;
    } else if (!found.length || !hasTyped) note = "Não achamos esta cidade. Você pode usar o que digitou.";
  }

  function fillState(code: string) {
    // The list may take a moment, and the person may have begun the state meanwhile.
    if (state || !asksState || getValues("state")) return;
    clearErrors("state");
    setValue("state", code, { shouldDirty: true });
  }

  return (
    <FormField label={label} error={fieldState.error?.message} help={note}>
      {(control) => (
        <>
          <Combobox
            {...control}
            ref={(element) => {
              field.ref(element);
              input.current = element;
            }}
            name={field.name}
            browse
            value={value}
            options={options.map((city) => ({ key: `${city.name}-${city.state}`, name: city.name, about: state ? undefined : city.state, city }))}
            onFocus={(event) => {
              setAsksState(Boolean(event.currentTarget.form?.elements.namedItem("state")));
              void load();
            }}
            onType={(text) => {
              setTyped(true);
              field.onChange(text);
            }}
            onPick={({ city }) => {
              setTyped(false);
              field.onChange(city.name);
              fillState(city.state);
            }}
            onBlur={() => {
              field.onBlur();
              if (!hasTyped) return;
              setTyped(false);
              // "goiania" is written as in the list. It may arrive only now, and what was typed since then stays.
              void load().then((list) => {
                const all = list?.citiesNamed(value, state) ?? [];
                if (!all.length || input.current?.value !== value) return;
                if (all[0].name !== value) field.onChange(all[0].name);
                if (all.length === 1) fillState(all[0].state);
              });
            }}
          />
          <p role="status" className="sr-only">
            {note}
          </p>
        </>
      )}
    </FormField>
  );
}
