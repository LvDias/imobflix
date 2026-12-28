"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import { AddressFields } from "@/components/shared/address-fields";
import { ClosedGroup } from "@/components/shared/closed-group";
import { FormField } from "@/components/shared/form-field";
import { nothingYet } from "@/components/shared/record-rows";
import { Value, Values } from "@/components/shared/values";
import { formatZipCode } from "@/components/shared/zip-code";
import { FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { RecordForm } from "../../record/components/record-form";
import { locationSchema, pointFields, toLocation, toPoints, typed, type LocationValues } from "../../record/schemas/location";
import { usePlaceSuggestions } from "../../shared/components/place-suggestions";
import { formatPlace } from "../../shared/format";
import { sameNameOf, useDevelopmentPlaces, useDevelopmentWrites } from "../api/use-developments";
import { EditableSection, type DevelopmentFormProps, type SectionProps } from "./editable-section";
import { useSameName } from "./use-same-name";

export function LocationSection(props: SectionProps) {
  const { city, complement, district, number, reference_points: points, state, street, zip_code } = props.development;
  return (
    <EditableSection {...props} Form={LocationForm} summary={formatPlace(props.development)}>
      <Values>
        <Value label="CEP">{zip_code && formatZipCode(zip_code)}</Value>
        <Value label="Rua">{street}</Value>
        <Value label="Número">{number}</Value>
        <Value label="Complemento">{complement}</Value>
        <Value label="Bairro">{district}</Value>
        <Value label="Cidade">
          {city}, {state}
        </Value>
        <Value label="Pontos de referência" wide>
          {points.length > 0 && (
            <ul>
              {points.map((point, index) => (
                <li key={index}>{point}</li>
              ))}
            </ul>
          )}
        </Value>
      </Values>
    </EditableSection>
  );
}

function LocationForm({ record, ...props }: DevelopmentFormProps) {
  const { reload, update } = useDevelopmentWrites();
  const sameName = useSameName();
  const form = useForm<LocationValues>({ resolver: zodResolver(locationSchema), defaultValues: toLocation(record) });
  const [state, city] = useWatch({ control: form.control, name: ["state", "city"] });
  const { suggestions, lists } = usePlaceSuggestions(useDevelopmentPlaces().data, state, city);
  const { name } = record;

  return (
    <RecordForm
      {...props}
      {...sameName.questionFor({ name, state, city })}
      form={form}
      fieldNames={{ reference_points: pointFields[0] }}
      isHandled={(error) => Boolean(sameNameOf(error))}
      onGone={() => void reload(record.id).catch(() => {})}
      save={(values) =>
        sameName.save({ name, state: values.state, city: values.city }, (accepts) =>
          update(record, {
            zip_code: typed(values.zip_code),
            street: typed(values.street),
            number: typed(values.number),
            complement: typed(values.complement),
            district: values.district.trim(),
            city: values.city.trim(),
            state: values.state,
            reference_points: toPoints(values),
            ...accepts,
          }),
        )
      }
    >
      <AddressFields fields={["zip_code", "street", "number", "complement"]} />
      <AddressFields fields={["district", "city", "state"]} suggestions={suggestions} />
      {lists}
      <ClosedGroup<LocationValues>
        title="Pontos de referência"
        optional
        startsOpen={record.reference_points.length > 0}
        names={pointFields}
        summary={(values) => toPoints(values).join(" · ") || nothingYet}
      >
        <FieldSet aria-label="Pontos de referência" className="gap-4">
          {pointFields.map((field, index) => (
            <FormField
              key={field}
              label={`Ponto ${index + 1}`}
              help={index === 0 ? "Exemplo: a 200 m do parque" : undefined}
              error={form.formState.errors[field]?.message}
            >
              {(aria) => <Input {...aria} {...form.register(field)} autoComplete="off" />}
            </FormField>
          ))}
        </FieldSet>
      </ClosedGroup>
    </RecordForm>
  );
}
