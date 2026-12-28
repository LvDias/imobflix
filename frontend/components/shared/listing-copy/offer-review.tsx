"use client";

import { useRef } from "react";
import { useFormContext, useWatch } from "react-hook-form";
import { RecordBlock } from "@/components/shared/record-block";
import { brokersText, type DeskDraft } from "./holds";
import { Warning } from "./offer-fields";
import { offerOf, type Offer } from "./offer-preview";
import type { OfferValues } from "./offer-schema";
import { useOfferedOn } from "./use-desk";
import { useOwnBroker, useOwnProperty } from "./use-own-property";

// The body of the page of the catalogue, which the route gives: a feature does not import another.
export type Preview = React.ComponentType<{ offer: Offer }>;

export function OfferReview({ draft, Preview }: { draft: DeskDraft; Preview: Preview }) {
  const { control } = useFormContext<OfferValues>();
  const [title, description, photos, audience, readers, isOnSite] = useWatch({
    control,
    name: ["title", "description", "photos", "audience", "readers", "is_on_site"],
  });
  const noteRef = useRef<HTMLParagraphElement>(null);
  const property = useOwnProperty(draft.property_id);
  const broker = useOwnBroker();
  const offeredOn = useOfferedOn(draft);
  return (
    <>
      <div className="space-y-2 text-sm">
        <p ref={noteRef} tabIndex={-1}>
          É isto que os outros corretores vão ver. O endereço não vai: eles veem só o bairro e pedem o endereço a você. Também não
          vão o proprietário, as anotações e os arquivos.
        </p>
        <p className="font-semibold">
          {audience === "everyone"
            ? "Quando estiver no catálogo, todos os corretores que participam veem."
            : `Quando estiver no catálogo, só ${brokersText(readers.length)} ${readers.length === 1 ? "vê" : "veem"}.`}
        </p>
      </div>
      <RecordBlock query={property} headingRef={noteRef} what="os dados do imóvel">
        {(record) => (
          <RecordBlock query={broker} headingRef={noteRef} what="o seu perfil">
            {(profile) => {
              const offer = offerOf({ title, description, photos }, draft, record, profile, offeredOn);
              if (!offer) {
                // Only a photo that was ready can be chosen, so with a price they are the ones that did not open.
                const areClosed = typeof record.sale_price_cents === "number" && photos.some(({ is_chosen }) => is_chosen);
                return (
                  <p className="text-sm">
                    {areClosed
                      ? "Ainda não há página para mostrar: as fotos escolhidas não abriram, e ficam de fora se você salvar assim. Para tentar de novo, feche e abra esta conferência."
                      : "Ainda não há página para mostrar: falta o preço de venda ou uma foto escolhida."}
                  </p>
                );
              }
              return (
                <div role="group" aria-label="Como os outros vão ver" className="space-y-2 rounded-lg border p-4">
                  {/* In the page it is the title. */}
                  <h4 className="text-base font-semibold wrap-anywhere">{offer.title}</h4>
                  <Preview offer={offer} />
                </div>
              );
            }}
          </RecordBlock>
        )}
      </RecordBlock>
      <Warning>
        <p>O catálogo não mostra o endereço, mas quem conhece a região pode reconhecer o prédio pelas fotos e pelos valores.</p>
        {isOnSite && <p>Seu site mostra a qualquer pessoa os mesmos textos e fotos.</p>}
      </Warning>
    </>
  );
}
