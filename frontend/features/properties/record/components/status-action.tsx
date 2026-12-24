"use client";

import { Controller, useForm } from "react-hook-form";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { usePropertyWrites, type Property } from "../../shared/api/use-properties";
import { hasRent, hasSale, keysOf, statuses, type PropertyStatus } from "../../shared/options";
import { PropertyForm, PropertySheet, type PropertyFormProps } from "./property-form";
import type { Editor } from "./use-editors";

export function StatusAction({ property, editor }: { property: Property; editor: Editor }) {
  return (
    <>
      <Button variant="outline" className="h-11 md:h-9" onClick={(event) => editor.show(event.currentTarget)}>
        Mudar situação
      </Button>
      <PropertySheet title="Mudar situação" property={property} editor={editor}>
        {(props) => <StatusForm {...props} />}
      </PropertySheet>
    </>
  );
}

function StatusForm(props: PropertyFormProps) {
  const { property } = props;
  const { setStatus } = usePropertyWrites();
  const form = useForm<{ status: PropertyStatus }>({ defaultValues: { status: property.status } });
  const options = keysOf(statuses)
    .filter((status) => (status !== "sold" || hasSale(property.purpose)) && (status !== "rented" || hasRent(property.purpose)))
    .map((value) => ({
      value,
      label: `${statuses[value].label}${value === property.status ? " (situação atual)" : ""}`,
    }));
  return (
    <PropertyForm
      {...props}
      form={form}
      isReady={({ status }) => {
        const changes = status !== property.status;
        if (!changes) props.onSaved();
        return Promise.resolve(changes);
      }}
      save={({ status }) => setStatus(property, status)}
      done={({ status }) => `Situação alterada para ${statuses[status].label}.`}
    >
      <Controller
        control={form.control}
        name="status"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="Situação"
            options={options}
            error={form.formState.errors.status?.message}
            onValueChange={onChange}
            className="gap-0"
          />
        )}
      />
    </PropertyForm>
  );
}
