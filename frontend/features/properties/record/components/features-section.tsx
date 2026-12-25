"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useMemo } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { nothingYet } from "@/components/shared/record-rows";
import { Value, Values } from "@/components/shared/values";
import { usePropertyWrites, type Property, type PropertyOverview } from "../../shared/api/use-properties";
import { DetailFields } from "../../shared/components/detail-fields";
import {
  checkDetails,
  choiceLabels,
  countLabels,
  reportTo,
  toDetails,
  toDetailsBody,
  totalAreaField,
  type CountField,
  type Details,
} from "../../shared/details";
import { hasField, privateAreaLabel, totalAreaLabel } from "../../shared/fields";
import { automaticTitle, formatArea, mainFeatures } from "../../shared/format";
import { keysOf, type Category } from "../../shared/options";
import { EditableSection, type SectionProps } from "./editable-section";
import { yesOrNo } from "./prices-section";
import { PropertyForm, type PropertyFormProps } from "./property-form";

function countText(property: Property | PropertyOverview, field: CountField) {
  const count = property[field];
  if (typeof count !== "number") return undefined;
  return field === "floor" && count === 0 ? "Térreo" : String(count);
}

export function FeaturesSection(props: SectionProps) {
  return (
    <EditableSection {...props} Form={FeaturesForm} summary={mainFeatures(props.property) || nothingYet}>
      <FeatureValues property={props.property} />
    </EditableSection>
  );
}

export function FeatureValues({ property }: { property: Property | PropertyOverview }) {
  const { category, private_area, total_area, total_area_unit } = property;
  return (
    <Values>
      {hasField(category, "private_area") && (
        <Value label={privateAreaLabel(category)}>{private_area && formatArea(private_area, "square_meter")}</Value>
      )}
      <Value label={totalAreaLabel(category)}>{total_area && formatArea(total_area, total_area_unit)}</Value>
      {keysOf(countLabels)
        .filter((field) => hasField(category, field))
        .map((field) => (
          <Value key={field} label={countLabels[field]}>
            {countText(property, field)}
          </Value>
        ))}
      {keysOf(choiceLabels)
        .filter((field) => hasField(category, field))
        .map((field) => (
          <Value key={field} label={choiceLabels[field]}>
            {yesOrNo(property[field])}
          </Value>
        ))}
    </Values>
  );
}

const schemaFor = (category: Category) =>
  z.custom<Details>().superRefine((values, context) => checkDetails(values, category, reportTo(context)));

function FeaturesForm(props: PropertyFormProps) {
  const { property } = props;
  const { category, district, title_is_manual } = property;
  const { update } = usePropertyWrites();
  const resolver = useMemo(() => zodResolver(schemaFor(category)), [category]);
  const form = useForm<Details>({ resolver, defaultValues: toDetails(property) });
  const typed = useWatch({ control: form.control, name: "bedrooms" }).trim();
  const bedrooms = /^\d{1,4}$/.test(typed) ? Number(typed) : null;
  return (
    <PropertyForm
      {...props}
      form={form}
      fieldNames={{ total_area: totalAreaField(category) }}
      save={(values) => update(property, toDetailsBody(values, category))}
    >
      <DetailFields category={category} />
      {!title_is_manual && (
        <p role="status" className="text-sm text-muted-foreground wrap-anywhere">
          Título: {automaticTitle(category, hasField(category, "bedrooms") ? bedrooms : null, district)}
        </p>
      )}
    </PropertyForm>
  );
}
