"use client";

import { Controller, useFormContext } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { Input } from "@/components/ui/input";

type Values = { name: string; whatsapp: string; email: string };
type Changed = { onChanged?: () => void };

export function NameField({ company, onChanged }: Changed & { company: boolean }) {
  const { formState, register } = useFormContext<Values>();
  return (
    <FormField label={company ? "Nome da empresa" : "Nome"} error={formState.errors.name?.message}>
      {(control) => <Input {...control} {...register("name", { onChange: onChanged })} autoComplete="off" />}
    </FormField>
  );
}

export function WhatsappField({ onChanged }: Changed) {
  const { control, formState } = useFormContext<Values>();
  return (
    <Controller
      control={control}
      name="whatsapp"
      render={({ field: { onChange, ...field } }) => (
        <InternationalPhoneField
          {...field}
          onChange={(phone) => {
            onChange(phone);
            onChanged?.();
          }}
          error={formState.errors.whatsapp?.message}
        />
      )}
    />
  );
}

export function EmailField({ onChanged }: Changed) {
  const { formState, register } = useFormContext<Values>();
  return (
    <FormField label="E-mail (opcional)" error={formState.errors.email?.message}>
      {(control) => (
        <Input {...control} {...register("email", { onChange: onChanged })} type="email" inputMode="email" autoComplete="off" />
      )}
    </FormField>
  );
}
