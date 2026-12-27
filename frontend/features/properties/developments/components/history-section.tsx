"use client";

import { useRef } from "react";
import { formatDay, localDateTime } from "@/components/shared/dates";
import { LoadMore } from "@/components/shared/load-more";
import { RecordBlock } from "@/components/shared/record-block";
import { RecordSection } from "@/components/shared/record-section";
import type { components } from "@/lib/api/schema";
import { Authorship } from "../../record/components/authorship";
import { useDevelopmentHistory, type DevelopmentHistoryEntry } from "../api/use-developments";

const sectionTexts: Record<components["schemas"]["DevelopmentSectionDto"], string> = {
  data: "Dados alterados",
  location: "Localização alterada",
  description: "Descrição alterada",
  private_notes: "Anotações internas alteradas",
};

function entryText({ floor_plan_name: plan, kind, price_list_starts_on: day, sections }: DevelopmentHistoryEntry) {
  const list = day ? `Tabela de ${formatDay(day)}` : "Tabela de preços";
  const texts: Record<DevelopmentHistoryEntry["kind"], string> = {
    registered: "Empreendimento cadastrado",
    updated: (sections ?? []).map((section) => sectionTexts[section]).join(". ") || "Empreendimento alterado",
    removed: "Empreendimento removido",
    restored: "Empreendimento restaurado",
    floor_plan_added: `Planta adicionada: ${plan}`,
    floor_plan_changed: `Planta alterada: ${plan}`,
    floor_plan_removed: `Planta removida: ${plan}`,
    price_list_added: `${list} adicionada`,
    price_list_corrected: `${list} corrigida`,
    price_list_removed: `${list} removida`,
  };
  return texts[kind];
}

export function HistorySection({ developmentId, ...section }: { id: string; title: string; developmentId: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLOListElement>(null);
  const query = useDevelopmentHistory(developmentId);
  const last = query.data?.rows[0];
  return (
    <RecordSection {...section} headingRef={headingRef} summary={last && `Última mudança em ${formatDay(localDateTime(last.changed_at).date)}`}>
      <RecordBlock query={query} headingRef={headingRef} what="o histórico">
        {({ rows }) => (
          <>
            <ol ref={listRef} className="divide-y">
              {rows.map((entry) => (
                <li key={entry.id} tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0 last:pb-0">
                  <p className="wrap-anywhere">{entryText(entry)}</p>
                  <Authorship {...entry} />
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
