"use client";

import { useEffect } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { usePropertyWrites, type Property } from "../../shared/api/use-properties";
import { useIsRented } from "../api/use-is-rented";
import { hasRent, hasSale, keysOf, statuses, type PropertyStatus } from "../../shared/options";
import type { DealSlots } from "./deal-slots";
import { PropertyForm, PropertySheet, type PropertyFormProps } from "./property-form";
import type { Editor } from "./use-editors";

export function StatusAction({
  property,
  editor,
  Deals,
}: {
  property: Property;
  editor: Editor;
  Deals: DealSlots["Counts"] | undefined;
}) {
  return (
    <>
      <Button variant="outline" className="h-11 md:h-9" onClick={(event) => editor.show(event.currentTarget)}>
        Mudar situação
      </Button>
      <PropertySheet title="Mudar situação" property={property} editor={editor}>
        {(props) => <StatusForm {...props} Deals={Deals} />}
      </PropertySheet>
    </>
  );
}

const leavesMarket: PropertyStatus[] = ["sold", "rented", "off_market"];

function StatusForm({ Deals, ...props }: PropertyFormProps & { Deals: DealSlots["Counts"] | undefined }) {
  const { property } = props;
  const { setStatus } = usePropertyWrites();
  const form = useForm<{ status: PropertyStatus }>({ defaultValues: { status: property.status } });
  const chosen = useWatch({ control: form.control, name: "status" });
  const isRented = useIsRented(property);
  const options = keysOf(statuses)
    .filter((status) => !isRented || ["rented", "sold", property.status].includes(status))
    .filter((status) => (status !== "sold" || hasSale(property.purpose)) && (status !== "rented" || hasRent(property.purpose)))
    .map((value) => ({
      value,
      label: `${statuses[value].label}${value === property.status ? " (situação atual)" : ""}`,
    }));
  // The rental may answer after the choice, and takes it out of the options.
  const isOffered = options.some(({ value }) => value === chosen);
  const { resetField } = form;
  useEffect(() => {
    if (!isOffered) resetField("status");
  }, [isOffered, resetField]);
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
      {isRented && (
        <p className="text-sm">Há uma locação em vigor. Para voltar ao mercado, encerre a locação.</p>
      )}
      {Deals && (
        <Deals propertyId={property.id}>
          {({ open }) => (
            <p role="status" className="text-sm empty:sr-only">
              {open > 0 &&
                chosen !== property.status &&
                leavesMarket.includes(chosen) &&
                (open === 1
                  ? "1 negócio em andamento usa este imóvel. Ele não muda."
                  : `${open} negócios em andamento usam este imóvel. Eles não mudam.`)}
            </p>
          )}
        </Deals>
      )}
    </PropertyForm>
  );
}
