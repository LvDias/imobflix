import type { components } from "@/lib/api/schema";
import { leftTheAgency } from "@/features/customers/shared/components/what-happens-to-properties";
import { DealTabLink } from "./deal-tab-link";

export type SharedDeal = components["schemas"]["SharedDealDto"];

export function WhatIsErased({ id, deals }: { id: string; deals: SharedDeal[] }) {
  const live = deals.filter(({ is_removed }) => !is_removed);
  const removed = deals.filter(({ is_removed }) => is_removed);
  return (
    <>
      <div id={id} className="space-y-4">
        <p>
          <strong className="font-semibold">Apaga de vez:</strong> nome, contatos, documentos, endereço, nascimento,
          anotações, arquivos, dados do interesse e o texto da linha do tempo e dos follow-ups.
        </p>
        <p>
          <strong className="font-semibold">Continua:</strong> os negócios, com valor, datas e etapa, em nome de
          “Pessoa removida”. A descrição, o checklist e os comentários também são apagados quando não há outra pessoa
          no negócio.
        </p>
      </div>
      {live.length > 0 && (
        <div className="space-y-2">
          <p id={`${id}-live`}>
            Nestes negócios há outra pessoa. Textos, arquivos e follow-ups dela ficam{live.every(({ has_left }) => has_left) ? " e podem citar" : "; confira se citam"} quem pediu.
          </p>
          <ul aria-labelledby={`${id}-live`} className="list-disc space-y-2 pl-5">
            {live.map((deal) => (
              <li key={deal.id} className="wrap-anywhere">
                {deal.has_left ? `${deal.property_title || "Negócio"} (${leftTheAgency})` : <DealTabLink deal={deal} />}
              </li>
            ))}
          </ul>
        </div>
      )}
      {removed.length > 0 && (
        <div className="space-y-2">
          <p id={`${id}-removed`}>Estes negócios removidos serão apagados, mesmo com outra pessoa neles.</p>
          <ul aria-labelledby={`${id}-removed`} className="list-disc space-y-2 pl-5">
            {removed.map((deal) => (
              <li key={deal.id} className="wrap-anywhere">
                {deal.property_title || "Negócio"}
              </li>
            ))}
          </ul>
        </div>
      )}
    </>
  );
}
