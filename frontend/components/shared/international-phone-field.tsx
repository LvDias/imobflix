"use client";

import { useState } from "react";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { FormField } from "./form-field";
import { formatInput } from "./format-input";
import { brazil, countries, countryOf, type Country } from "./international-phone";
import { formatPhone } from "./phone-field";

const maxDigits = 15;
const onlyDigits = (text: string) => text.replace(/\D/g, "");

function nationalText({ code }: Country, typed: string) {
  return code === brazil.code ? formatPhone(typed) : onlyDigits(typed).slice(0, maxDigits - code.length);
}

function toPhone({ code }: Country, national: string) {
  const digits = onlyDigits(national);
  return digits && `+${code}${digits}`;
}

export function InternationalPhoneField({
  value,
  onChange,
  label = "WhatsApp",
  help,
  error,
  ...props
}: Omit<React.ComponentProps<"input">, "type" | "value" | "onChange" | "className"> & {
  value: string;
  onChange: (phone: string) => void;
  label?: string;
  help?: string;
  error?: string;
}) {
  const [chosen, setChosen] = useState(brazil);
  const saved = value.startsWith(`+${chosen.code}`) ? chosen : countryOf(value.slice(1));
  const country = saved ?? chosen;
  const text = saved ? nationalText(country, value.slice(country.code.length + 1)) : value;

  function type(input: HTMLInputElement) {
    if (!/^\D*\+/.test(input.value)) return change(input, country, input.value);
    const digits = onlyDigits(input.value);
    const dialed = digits.startsWith(country.code) ? country : countryOf(digits);
    if (dialed) change(input, dialed, digits.slice(dialed.code.length));
    else onChange(`+${digits}`);
  }

  function change(input: HTMLInputElement, next: Country, typed: string) {
    const national = nationalText(next, typed);
    formatInput(input, () => national);
    setChosen(next);
    onChange(toPhone(next, national));
  }

  return (
    <div className="@container">
      <div className="grid items-start gap-4 @sm:grid-cols-[2fr_3fr]">
        <FormField label="País">
          {(control) => (
            <NativeSelect
              {...control}
              disabled={props.disabled}
              value={country.region}
              onChange={(event) => {
                const next = countries.find(({ region }) => region === event.target.value) ?? brazil;
                setChosen(next);
                onChange(toPhone(next, nationalText(next, text)));
              }}
            >
              {countries.map(({ region, code, name }) => (
                <NativeSelectOption key={region} value={region}>
                  {name} +{code}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          )}
        </FormField>
        <FormField label={label} help={help} error={error}>
          {(control) => (
            <Input
              autoComplete="off"
              {...props}
              {...control}
              type="tel"
              inputMode="tel"
              className="tabular-nums"
              value={text}
              onChange={(event) => type(event.currentTarget)}
            />
          )}
        </FormField>
      </div>
    </div>
  );
}
