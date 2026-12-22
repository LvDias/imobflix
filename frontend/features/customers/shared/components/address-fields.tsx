"use client";

import { useFormContext } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { formatInput } from "@/components/shared/format-input";
import { StateSelect } from "@/components/shared/option-select";
import { formatZipCode } from "@/components/shared/zip-code";
import { Input } from "@/components/ui/input";
import type { AddressValues } from "../schemas/identity";

const labels: Record<keyof AddressValues, string> = {
  zip_code: "CEP",
  street: "Rua",
  number: "Número",
  complement: "Complemento (opcional)",
  district: "Bairro",
  city: "Cidade",
  state: "Estado (UF)",
};

const addressFields = Object.keys(labels) as (keyof AddressValues)[];

export function AddressFields({ fields = addressFields }: { fields?: (keyof AddressValues)[] }) {
  const { formState, register } = useFormContext<AddressValues>();
  const zipCode = register("zip_code");
  return (
    <>
      {addressFields
        .filter((name) => fields.includes(name))
        .map((name) => (
          <FormField key={name} label={labels[name]} error={formState.errors[name]?.message}>
            {(control) => {
              if (name === "state") return <StateSelect {...control} {...register(name)} autoComplete="off" />;
              if (name !== "zip_code") return <Input {...control} {...register(name)} autoComplete="off" />;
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
