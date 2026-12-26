import { Card } from "@/components/ui/card";
import type { DeparturePreview } from "../api/use-departure";
import { firstOnesText, propertiesText } from "./departure-texts";
import { ClosedSection } from "./folded-section";

type Properties = DeparturePreview["properties"];

// One more line of each group of the summary. Nothing for who looks after no property.
export function PropertiesTotal({ total, suffix = "" }: { total: number; suffix?: string }) {
  return total > 0 && <p>{`${propertiesText(total)}${suffix}`}</p>;
}

// `who`: the name of the person who is being removed; without it, the reader is the one who leaves.
export function DepartingProperties({ properties, who }: { properties: Properties; who?: string }) {
  const { goes, held, stays } = properties;
  const notYet = who ? "à conta do corretor" : "à sua conta";
  // The copy leaves out a property that is rented.
  const rentedText = (code: string) =>
    `${code} tem uma locação em vigor. Por enquanto, ele não chega ${notYet}`;
  const arrives = (one: boolean) => `por enquanto não ${one ? "chega" : "chegam"} ${notYet}`;
  return (
    <>
      {goes.total > 0 && (
        <ClosedSection
          title={who ? "Imóveis que saem da imobiliária" : "Imóveis que vão com você"}
          summary={`${propertiesText(goes.total)}.${rentalsText(goes, who ? () => "a imobiliária deixa de ver" : arrives)}`}
        >
          <p className="text-sm">Vão com fotos, arquivos, autorização e histórico de preços.</p>
          <PropertyList
            list={goes}
            rentalText={(code) => `${rentedText(code)}. A imobiliária deixa de ver a locação.`}
          />
        </ClosedSection>
      )}
      {held.total > 0 && (
        <ClosedSection
          title="Imóveis que esperam"
          summary={`${propertiesText(held.total)}. ${waitText(held.total, who)} quando a retenção acabar.${rentalsText(held, arrives)}`}
        >
          <p className="text-sm">
            Esperam porque um cliente ligado a eles está em um negócio retido.{" "}
            {who ? "Saem da imobiliária" : "Vão com você"} quando a retenção acabar. Até lá, ninguém pode mudar nada
            neles, e só o titular e os administradores os veem.
          </p>
          <PropertyList
            list={held}
            rentalText={(code) => `${rentedText(code)}, mesmo depois da retenção.`}
          />
        </ClosedSection>
      )}
      {stays.total > 0 && (
        <ClosedSection
          title="Imóveis que ficam"
          summary={`${propertiesText(stays.total)}. ${captorText(stays.total, who)}`}
        >
          <p className="text-sm">
            Os imóveis da imobiliária ficam nela, com arquivos e autorização.{" "}
            {who
              ? "Ficam sem captador: depois, encontre estes imóveis em Imóveis, com o filtro “Sem captador”."
              : "Você deixa de ser o captador."}
          </p>
          <PropertyList list={stays} />
        </ClosedSection>
      )}
    </>
  );
}

const waitText = (total: number, who?: string) => {
  if (who) return total === 1 ? "Sai da imobiliária" : "Saem da imobiliária";
  return total === 1 ? "Vai com você" : "Vão com você";
};
const captorText = (total: number, who?: string) => {
  if (!who) return "Você deixa de ser o captador.";
  return total === 1 ? "Fica sem captador." : "Ficam sem captador.";
};

// The API lists only the first ones, the rented before: with a part of the list, the closed line gives no number,
// and none among them means none at all.
function rentalsText({ data, total }: Properties["goes"], effect: (one: boolean) => string) {
  const rented = data.filter(({ has_rental_in_force }) => has_rental_in_force).length;
  if (data.length < total) {
    return rented > 0
      ? ` Há imóveis com locação em vigor, que ${effect(false)}.`
      : " Nenhum com locação em vigor.";
  }
  return rented > 0 ? ` ${rented} com locação em vigor, que ${effect(rented === 1)}.` : "";
}

// What only can be solved before the departure, and what does not go: always in sight.
export function PropertiesLeftBehind({ properties: { removed, leaves_private_notes }, who }: { properties: Properties; who?: string }) {
  return (
    <>
      {removed > 0 && <li>{removedText(removed, who)}</li>}
      {leaves_private_notes && <li>As anotações internas dos imóveis ficam na imobiliária.</li>}
    </>
  );
}

// Only the captor restores one of their own, and nobody can after the departure.
function removedText(count: number, who?: string) {
  if (!who) {
    return count === 1
      ? "1 imóvel removido não vai. Para levar, restaure antes de sair."
      : `${count} imóveis removidos não vão. Para levar, restaure antes de sair.`;
  }
  return count === 1
    ? `1 imóvel que ${who} removeu não sai. Só ${who} pode restaurar, e só antes da saída.`
    : `${count} imóveis que ${who} removeu não saem. Só ${who} pode restaurar, e só antes da saída.`;
}

function PropertyList({
  list: { data, total },
  rentalText,
}: {
  list: Properties["goes"];
  rentalText?: (code: string) => string;
}) {
  const more = firstOnesText(data.length, total);
  return (
    <>
      <Card className="py-0">
        <ul className="divide-y px-4">
          {data.map(({ id, code, title, city, has_rental_in_force }) => (
            <li key={id} className="space-y-1 py-4 text-sm wrap-anywhere">
              <h3 className="font-semibold">{title}</h3>
              <p>
                {code}, {city}
              </p>
              {rentalText && has_rental_in_force && <p>{rentalText(code)}</p>}
            </li>
          ))}
        </ul>
      </Card>
      {more && <p className="text-sm text-muted-foreground">{more}</p>}
    </>
  );
}
