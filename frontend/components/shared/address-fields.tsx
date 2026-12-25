"use client";

import { useFormContext } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { formatInput } from "@/components/shared/format-input";
import { CityField, StateField } from "@/components/shared/place-fields";
import { formatZipCode } from "@/components/shared/zip-code";
import { Input } from "@/components/ui/input";
import type { City } from "@/lib/cities";

export type AddressField = "zip_code" | "street" | "number" | "complement" | "district" | "city" | "state";

const labels: Record<AddressField, string> = {
  zip_code: "CEP",
  street: "Rua",
  number: "Número",
  complement: "Complemento (opcional)",
  district: "Bairro",
  city: "Cidade",
  state: "Estado (UF)",
};

const addressFields = Object.keys(labels) as AddressField[];

// `suggestions` has what the account already wrote: the cities, and the id of the <datalist> of the neighborhoods.
export function AddressFields({
  fields = addressFields,
  suggestions = {},
  recordedState,
}: {
  fields?: AddressField[];
  suggestions?: { city?: City[]; district?: string };
  recordedState?: string;
}) {
  const { formState, register } = useFormContext<Record<AddressField, string>>();
  return (
    <>
      {addressFields
        .filter((name) => fields.includes(name))
        .map((name) => {
          if (name === "state") return <StateField key={name} label={labels[name]} />;
          if (name === "city") return <CityField key={name} label={labels[name]} used={suggestions.city} recorded={recordedState} />;
          return (
            <FormField key={name} label={labels[name]} error={formState.errors[name]?.message}>
              {(control) => {
                if (name !== "zip_code") {
                  const list = name === "district" ? suggestions.district : undefined;
                  return <Input {...control} {...register(name)} autoComplete="off" list={list} />;
                }
                // Only where it shows: a form without it would count as changed for a value that is not in its defaults.
                const zipCode = register(name);
                return (
                  <Input
                    {...control}
                    {...zipCode}
                    inputMode="numeric"
                    autoComplete="off"
                    className="tabular-nums"
                    onChange={(event) => {
                      formatInput(event.currentTarget, formatZipCode);
                      void zipCode.onChange(event);
                    }}
                  />
                );
              }}
            </FormField>
          );
        })}
    </>
  );
}
