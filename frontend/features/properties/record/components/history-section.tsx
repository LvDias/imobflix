"use client";

import { useRef } from "react";
import { LoadMore } from "@/components/shared/load-more";
import { formatDay, localDateTime } from "@/components/shared/dates";
import { RecordBlock } from "@/components/shared/record-block";
import { RecordSection } from "@/components/shared/record-section";
import type { components } from "@/lib/api/schema";
import { priceKindLabels, statuses } from "../../shared/options";
import { usePropertyHistory, type HistoryEntry } from "../api/use-property-history";
import { Authorship } from "./authorship";
import { PriceChangeText } from "./price-history";

// Only which part changed: the values would keep an address that was corrected.
const sectionTexts: Record<components["schemas"]["PropertySectionDto"], string> = {
  purpose_and_title: "Finalidade e título alterados",
  prices: "Preços alterados",
  features: "Características alteradas",
  location: "Localização alterada",
  description: "Descrição alterada",
  private_notes: "Anotações internas alteradas",
  owners: "Proprietários alterados",
  registry_number: "Matrícula alterada",
  captor: "Captador alterado",
  side: "Mudou de quem é o imóvel",
  referral: "Indicação",
};

function EntryText({ entry }: { entry: HistoryEntry }) {
  const { from_status, kind, price, sections, to_status } = entry;
  if (kind === "registered") return "Imóvel cadastrado";
  if (kind === "arrived") return "Imóvel chegou de uma imobiliária";
  if (kind === "removed") return "Imóvel removido";
  if (kind === "restored") return "Imóvel restaurado";
  if (kind === "price_changed" && price) {
    return (
      <>
        {priceKindLabels[price.kind]}: <PriceChangeText price={price} />
      </>
    );
  }
  if (kind === "status_changed") {
    // Before it arrived, changed by somebody else.
    if (!to_status) return "Situação alterada";
    return `Situação alterada${from_status ? ` de ${statuses[from_status].label}` : ""} para ${statuses[to_status].label}`;
  }
  return (sections ?? []).map((section) => sectionTexts[section]).join(". ") || "Imóvel alterado";
}

export function HistorySection({ propertyId, ...section }: { id: string; title: string; propertyId: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLOListElement>(null);
  const query = usePropertyHistory(propertyId);
  const last = query.data?.rows[0];
  return (
    <RecordSection {...section} headingRef={headingRef} summary={last && `Última mudança em ${formatDay(localDateTime(last.changed_at).date)}`}>
      <RecordBlock query={query} headingRef={headingRef} what="o histórico">
        {({ rows }) => (
          <>
            <ol ref={listRef} className="divide-y">
              {rows.map((entry) => (
                <li key={entry.id} tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0 last:pb-0">
                  <p>
                    <EntryText entry={entry} />
                  </p>
                  {entry.reason && <p className="whitespace-pre-line wrap-anywhere">Motivo: {entry.reason}</p>}
                  <Authorship {...entry} isBySystem={entry.kind === "arrived"} />
                </li>
              ))}
            </ol>
            <LoadMore query={query} listRef={listRef}>
              Carregar mais
            </LoadMore>
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}
