import { ExternalLink } from "lucide-react";
import type { components } from "@/lib/api/schema";

type OwnedProperty = components["schemas"]["OwnedPropertyDto"];

const copiedTitle = (
  <p>Os negócios ligados a estes imóveis guardam uma cópia do título. Confira se ela cita a pessoa.</p>
);

export function WhatHappensToProperties({ id, properties }: { id: string; properties: OwnedProperty[] }) {
  if (properties.length === 0) return null;
  const erased = properties.filter(({ has_other_owners }) => !has_other_owners);
  const kept = properties.filter(({ has_other_owners }) => has_other_owners);
  return (
    <section aria-labelledby={`${id}-title`} className="space-y-4">
      <h3 id={`${id}-title`} className="text-base font-semibold">
        Imóveis desta pessoa
      </h3>
      {erased.length > 0 && (
        <div id={id} className="space-y-2">
          <p id={`${id}-erased`}>Nestes imóveis não há outro proprietário. Quase tudo é apagado:</p>
          <ul aria-labelledby={`${id}-erased`} className="list-disc space-y-2 pl-5">
            {erased.map((property) => (
              <li key={property.id} className="wrap-anywhere">
                <Name property={property} />
              </li>
            ))}
          </ul>
          <p>
            <strong className="font-semibold">Sai:</strong> endereço, bairro, matrícula, título, descrição, áreas,
            características, condomínio, IPTU, condições de venda e locação, anotações e fotos.{" "}
            <strong className="font-semibold">Fica:</strong> código, finalidade, categoria, cidade, preços de venda e de
            aluguel e negócios. O imóvel vai para Fora do mercado e não pode mais ser editado.
          </p>
          {copiedTitle}
        </div>
      )}
      {kept.length > 0 && (
        <div className="space-y-2">
          <p id={`${id}-kept`}>
            Estes imóveis têm outro proprietário e continuam como estão, com as fotos. Confira se os textos citam quem
            pediu:
          </p>
          <ul aria-labelledby={`${id}-kept`} className="list-disc space-y-2 pl-5">
            {kept.map((property) => (
              <li key={property.id} className="wrap-anywhere">
                {property.is_removed ? <Name property={property} /> : <TabLink property={property} />}
              </li>
            ))}
          </ul>
          {copiedTitle}
        </div>
      )}
    </section>
  );
}

function Name({ property: { code, title, is_removed } }: { property: OwnedProperty }) {
  return `${code}, ${title}${is_removed ? " (removido)" : ""}`;
}

function TabLink({ property }: { property: OwnedProperty }) {
  return (
    <a href={`/imoveis/${property.id}`} target="_blank" rel="noopener" className="text-primary underline">
      <Name property={property} />
      <ExternalLink className="ml-1 inline size-3.5" aria-hidden />
      <span className="sr-only"> (abre em nova aba)</span>
    </a>
  );
}
