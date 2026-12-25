"use client";

import { nothingYet } from "@/components/shared/record-rows";
import { RecordSection } from "@/components/shared/record-section";
import { Value, Values } from "@/components/shared/values";
import type { PropertyOverview } from "../../shared/api/use-properties";
import { hasField } from "../../shared/fields";
import { formatPlace, mainFeatures } from "../../shared/format";
import { FeatureValues } from "./features-section";
import { LongText } from "./long-text";
import { priceSummary, PriceValuesOf } from "./prices-section";

type Heading = { id: string; title: string };

// What the team reads of a property of the agency, and what is left for who reads all of it when the rest does not come.
export function OverviewSections({
  overview,
  headings,
}: {
  overview: PropertyOverview;
  headings: Record<"prices" | "features" | "location" | "description", Heading>;
}) {
  const { captor, sees_everything } = overview.listing;
  return (
    <>
      <RecordSection {...headings.prices} summary={priceSummary(overview)}>
        <PriceValuesOf property={overview} />
      </RecordSection>
      <RecordSection {...headings.features} summary={mainFeatures(overview) || nothingYet}>
        <FeatureValues property={overview} />
      </RecordSection>
      <RecordSection {...headings.location} summary={formatPlace(overview)}>
        <Values>
          <Value label="Bairro">{overview.district}</Value>
          <Value label="Cidade">
            {overview.city}, {overview.state}
          </Value>
          {hasField(overview.category, "condominium_name") && (
            <Value label="Condomínio">{overview.condominium_name}</Value>
          )}
        </Values>
        {!sees_everything && (
          <p className="text-sm text-muted-foreground wrap-anywhere">
            {captor
              ? `O proprietário e o endereço exato ficam com o captador. Para saber ou marcar uma visita, fale com ${captor.name}.`
              : "O proprietário e o endereço exato não aparecem aqui. Para saber ou marcar uma visita, fale com o titular ou um administrador."}
          </p>
        )}
      </RecordSection>
      <RecordSection {...headings.description} summary={overview.description ? "Preenchida" : nothingYet}>
        <LongText>{overview.description}</LongText>
      </RecordSection>
    </>
  );
}
