"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ExternalLink } from "lucide-react";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { FilledValues } from "@/components/shared/filled-values";
import { AddressFields } from "@/components/shared/address-fields";
import { ClosedGroup } from "@/components/shared/closed-group";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { nothingYet } from "@/components/shared/record-rows";
import { formatZipCode } from "@/components/shared/zip-code";
import { FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { useCurrentUser } from "@/lib/session";
import { findMatches, usePlaces, usePropertyWrites, type PropertyMatch } from "../../shared/api/use-properties";
import { usePlaceSuggestions } from "../../shared/components/place-suggestions";
import { hasField } from "../../shared/fields";
import { formatPlace } from "../../shared/format";
import {
  addressKey,
  locationSchema,
  pointFields,
  toAddress,
  toLocation,
  toLocationChange,
  toPoints,
  type LocationValues,
} from "../schemas/location";
import { EditableSection, type SectionProps } from "./editable-section";
import { PropertyForm, type PropertyFormProps } from "./property-form";

export function LocationSection(props: SectionProps) {
  const { property } = props;
  const { reference_points: points, zip_code } = property;
  return (
    <EditableSection {...props} Form={LocationForm} summary={formatPlace(property)}>
      <p className="text-sm text-muted-foreground">
        {property.listing
          ? "O endereço exato só aparece para o captador, o titular e os administradores."
          : "O endereço exato só aparece para quem tem acesso aos imóveis desta conta."}
      </p>
      <FilledValues
        rows={[
          { label: "CEP", value: zip_code && formatZipCode(zip_code) },
          { label: "Rua", value: property.street },
          { label: "Número", value: property.number },
          { label: "Complemento", value: property.complement },
          { label: "Bloco", value: property.block },
          { label: "Unidade", value: property.unit },
          { label: "Bairro", value: property.district },
          { label: "Cidade", value: `${property.city}, ${property.state}` },
          hasField(property.category, "condominium_name") && { label: "Condomínio", value: property.condominium_name },
          {
            label: "Pontos de referência",
            wide: true,
            value: points.length > 0 && (
              <ul>
                {points.map((point, index) => (
                  <li key={index}>{point}</li>
                ))}
              </ul>
            ),
          },
        ]}
      />
    </EditableSection>
  );
}

function LocationForm(props: PropertyFormProps) {
  const { property } = props;
  const { update } = usePropertyWrites();
  const [asked, setAsked] = useState<{ address: string; matches: PropertyMatch[] }>();
  const form = useForm<LocationValues>({ resolver: zodResolver(locationSchema), defaultValues: toLocation(property) });
  const { control, formState, register } = form;
  const [state, city] = useWatch({ control, name: ["state", "city"] });
  const { suggestions, lists } = usePlaceSuggestions(usePlaces().data, state, city);
  const [zip_code, street, number, complement, block, unit] = useWatch({
    control,
    name: ["zip_code", "street", "number", "complement", "block", "unit"],
  });
  const saved = addressKey(toLocation(property));
  const current = addressKey({ zip_code, street, number, complement, block, unit });
  // Changing the address takes the question away, and the next save asks again.
  const matches = asked?.address === current ? asked.matches : [];

  async function isReady(values: LocationValues) {
    const address = toAddress(values);
    const key = addressKey(values);
    if (asked?.address === key || key === saved || !address.zip_code || !address.number) return true;
    const found = await findMatches(address, property.id);
    setAsked({ address: key, matches: found });
    return found.length === 0;
  }

  const [district, typedCity] = useWatch({ control, name: ["district", "city"] });
  // The property goes on saying it after the account may not have a site any more.
  const hasSite = useCurrentUser().data?.site_enabled;
  const isMoved = district.trim() !== property.district || typedCity.trim() !== property.city || state.trim().toUpperCase() !== property.state;

  const field = (name: keyof LocationValues, label: string, help?: string) => (
    <FormField key={name} label={label} help={help} error={formState.errors[name]?.message}>
      {(aria) => <Input {...aria} {...register(name)} autoComplete="off" />}
    </FormField>
  );

  return (
    <PropertyForm
      {...props}
      form={form}
      fieldNames={{ reference_points: pointFields[0] }}
      isReady={isReady}
      save={(values) => update(property, toLocationChange(values, property.category))}
      saveLabel={matches.length > 0 ? "Salvar mesmo assim" : undefined}
      notice={
        <>
          {hasSite && property.site?.is_checked && isMoved && (
            <p role="status" className="text-sm">
              Ao salvar o bairro, a cidade ou o estado, este imóvel sai do site até alguém conferir os textos e as fotos de novo.
            </p>
          )}
          {matches.length > 0 && <SameAddress matches={matches} />}
        </>
      }
    >
      <AddressFields fields={["zip_code", "street", "number", "complement"]} />
      {field("block", "Bloco")}
      {field("unit", "Unidade")}
      <AddressFields fields={["district", "city", "state"]} suggestions={suggestions} />
      {lists}
      {hasField(property.category, "condominium_name") && field("condominium_name", "Condomínio")}
      <ClosedGroup<LocationValues>
        title="Pontos de referência"
        optional
        startsOpen={property.reference_points.length > 0}
        names={pointFields}
        summary={(values) => toPoints(values).join(" · ") || nothingYet}
      >
        <FieldSet aria-label="Pontos de referência" className="gap-4">
          {pointFields.map((name, index) =>
            field(name, `Ponto ${index + 1}`, index === 0 ? "Exemplo: a 200 m do parque" : undefined),
          )}
        </FieldSet>
      </ClosedGroup>
    </PropertyForm>
  );
}

function SameAddress({ matches }: { matches: PropertyMatch[] }) {
  return (
    <div
      ref={focusOnMount}
      tabIndex={-1}
      role="group"
      aria-label="Este imóvel já está cadastrado?"
      className="space-y-2 rounded-lg border p-4 text-sm"
    >
      <p className="font-semibold">Este imóvel já está cadastrado?</p>
      <ul className="space-y-2">
        {matches.map(({ id, code, title }) => (
          <li key={id} className="wrap-anywhere">
            <a
              href={`/imoveis/${id}`}
              target="_blank"
              rel="noopener"
              aria-label={`${code}, ${title} (abre em nova aba)`}
              className="inline-flex min-h-6 items-center gap-1 text-primary underline"
            >
              {code}, {title}
              <ExternalLink className="size-3.5 shrink-0" aria-hidden />
            </a>
            . Mesmo endereço.
          </li>
        ))}
      </ul>
    </div>
  );
}
