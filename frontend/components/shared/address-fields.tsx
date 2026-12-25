"use client";

import { useFormContext } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { formatInput } from "@/components/shared/format-input";
import { StateSelect } from "@/components/shared/option-select";
import { formatZipCode } from "@/components/shared/zip-code";
import { Input } from "@/components/ui/input";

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

// `suggestions` has the id of the <datalist> of a field.
export function AddressFields({
  fields = addressFields,
  suggestions = {},
}: {
  fields?: AddressField[];
  suggestions?: Partial<Record<AddressField, string>>;
}) {
  const { formState, register } = useFormContext<Record<AddressField, string>>();
  return (
    <>
      {addressFields
        .filter((name) => fields.includes(name))
        .map((name) => (
          <FormField key={name} label={labels[name]} error={formState.errors[name]?.message}>
            {(control) => {
              if (name === "state") return <StateSelect {...control} {...register(name)} autoComplete="off" />;
              if (name !== "zip_code") {
                return <Input {...control} {...register(name)} autoComplete="off" list={suggestions[name]} />;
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
        ))}
    </>
  );
}
