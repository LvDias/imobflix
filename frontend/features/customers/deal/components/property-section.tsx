"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";
import type { z } from "zod";
import { FilledValues } from "@/components/shared/filled-values";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/money-text";
import { parseMoney } from "@/components/shared/money";
import { RowNote } from "@/components/shared/record-rows";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { formatDay } from "@/features/customers/shared/components/dates";
import { isRental, reais } from "@/features/customers/shared/components/history-text";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { ValueAndFee } from "@/features/customers/shared/components/value-and-fee";
import { savedPercentage, toFeeBody, toFeeValues } from "@/features/customers/shared/schemas/fee";
import { useCurrentUser } from "@/lib/session";
import { useDealWrites, type Deal } from "../api/use-deal";
import { propertySchema, propertyUseLabels } from "../schemas/deal";
import type { DevelopmentSlots, PropertySlots } from "@/features/customers/shared/components/property-slots";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { DevelopmentLink } from "./development-link";
import { titleHelp } from "@/features/customers/shared/components/development-texts";
import { DealForm, DealSheet, type DealFormProps } from "./deal-sheet";
import { EditButton } from "./edit-button";
import { PropertyLink } from "./property-link";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";

export type PropertyField = "property_title" | "value" | "fee";

const lineFields = [
  { name: "property_title", label: "Título do imóvel (opcional)" },
  { name: "development", label: "Empreendimento (opcional)" },
  { name: "floor_plan", label: "Planta (opcional)" },
] as const;

export function useCanClose() {
  return useCurrentUser().data?.workspace?.permissions.includes("deal:close") ?? false;
}

function FeeText({ fee }: { fee: NonNullable<Deal["fee"]> }) {
  const percentage = savedPercentage(fee.percentage);
  if (typeof fee.amount_cents !== "number") return `${percentage}%`;
  return (
    <>
      <Money cents={fee.amount_cents} />
      {percentage && ` (${percentage}%)`}
    </>
  );
}

export function PropertySection({
  deal,
  control,
  first,
  headingRef,
  slots,
  developmentSlots,
  onEdit,
  ...section
}: {
  id: string;
  title: string;
  deal: Deal;
  control: SheetControl;
  first: PropertyField | undefined;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  slots: PropertySlots | undefined;
  developmentSlots: DevelopmentSlots | undefined;
  onEdit: (opener: HTMLElement) => void;
}) {
  const rental = isRental(deal);
  // A rental has no commission yet, and its property is only typed.
  const seesFee = useCanClose() && !rental;
  const { canRead, canReadDevelopments } = usePropertyAccess();
  const { closed_on, days_to_close, fee, property_use, value_cents } = deal;
  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      // Only the value: the fee is never on a closed row, the phone may be next to the customer.
      summary={typeof value_cents === "number" ? reais(value_cents) : "Sem valor"}
      action={!closed_on && <EditButton of={section.title} onClick={(event) => onEdit(event.currentTarget)} />}
    >
      {slots && canRead && !rental && (
        <div className="flex flex-wrap gap-2 empty:hidden">
          <RowNote text={deal.is_link_unavailable && "Imóvel não está mais disponível para você"} />
          <PropertyLink deal={deal} slots={slots} headingRef={headingRef} />
          {developmentSlots && canReadDevelopments && (
            <DevelopmentLink deal={deal} slots={developmentSlots} headingRef={headingRef} />
          )}
        </div>
      )}
      <FilledValues
        rows={[
          { label: "Título do imóvel", value: deal.property_title, wide: true },
          { label: "Empreendimento", value: deal.development },
          { label: "Planta", value: deal.floor_plan },
          { label: "Uso", value: property_use && propertyUseLabels[property_use] },
          { label: "Tipo", value: deal.property_type },
          { label: rental ? "Aluguel por mês" : "Valor", value: typeof value_cents === "number" && <Money cents={value_cents} /> },
          seesFee && { label: "Honorários", value: fee && <FeeText fee={fee} /> },
          Boolean(closed_on) && {
            label: "Data de fechamento",
            value: closed_on && <time dateTime={closed_on}>{formatDay(closed_on)}</time>,
          },
          Boolean(closed_on) &&
            typeof days_to_close === "number" && {
              label: "Prazo total",
              value: `${days_to_close} ${days_to_close === 1 ? "dia" : "dias"}`,
            },
        ]}
      />
      <DealSheet title={`Editar ${section.title}`} deal={deal} control={control}>
        {(props) => <PropertyForm {...props} first={first} seesFee={seesFee} />}
      </DealSheet>
    </RecordSection>
  );
}

function PropertyForm({
  first,
  seesFee,
  ...props
}: DealFormProps & { first: PropertyField | undefined; seesFee: boolean }) {
  const { deal } = props;
  const { update } = useDealWrites(deal.id);
  const form = useForm<z.input<typeof propertySchema>, unknown, z.output<typeof propertySchema>>({
    resolver: zodResolver(propertySchema),
    defaultValues: {
      ...toFeeValues(deal.value_cents, deal.fee),
      property_title: deal.property_title ?? "",
      development: deal.development ?? "",
      floor_plan: deal.floor_plan ?? "",
      property_use: deal.property_use ?? "",
      property_type: deal.property_type ?? "",
    },
  });
  const { formState, getValues, register } = form;
  const { errors } = formState;
  return (
    <DealForm
      {...props}
      form={form}
      recordId={deal.id}
      fieldNames={() => ({ value_cents: "value", fee: `fee_${getValues("fee_typed")}` })}
      save={(values) =>
        update(deal.version, {
          property_title: values.property_title || null,
          development: values.development || null,
          floor_plan: values.floor_plan || null,
          property_use: values.property_use || null,
          property_type: values.property_type || null,
          value_cents: parseMoney(values.value) ?? null,
          ...(seesFee && { fee: toFeeBody(values) }),
        })
      }
    >
      {lineFields.map(({ name, label }) => (
        <FormField
          key={name}
          label={label}
          help={name === "property_title" ? titleHelp(Boolean(deal.linked_development)) : undefined}
          error={errors[name]?.message}
        >
          {(control) => <Input {...control} {...register(name)} autoComplete="off" autoFocus={first === name} />}
        </FormField>
      ))}
      <FormField label="Uso (opcional)" error={errors.property_use?.message}>
        {(control) => (
          <NativeSelect {...control} {...register("property_use")}>
            <NativeSelectOption value="">Não informado</NativeSelectOption>
            {Object.entries(propertyUseLabels).map(([value, label]) => (
              <NativeSelectOption key={value} value={value}>
                {label}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      <FormField label="Tipo (opcional)" help="Exemplo: apartamento, casa, lote." error={errors.property_type?.message}>
        {(control) => <Input {...control} {...register("property_type")} autoComplete="off" />}
      </FormField>
      <ValueAndFee
        label={isRental(deal) ? "Aluguel por mês em reais (opcional)" : "Valor em reais (opcional)"}
        withFee={seesFee}
        first={first === "property_title" ? undefined : first}
      />
    </DealForm>
  );
}
