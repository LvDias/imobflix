import { Card } from "@/components/ui/card";
import type { DeparturePreview } from "../api/use-departure";
import { firstOnesText, propertiesText } from "./departure-texts";
import { Section } from "./held-deals";

type Properties = DeparturePreview["properties"];

// One more line of each group of the summary. Nothing for who looks after no property.
export function PropertiesTotal({ total, suffix = "" }: { total: number; suffix?: string }) {
  return total > 0 && <p>{`${propertiesText(total)}${suffix}`}</p>;
}

// `who`: the name of the person who is being removed; without it, the reader is the one who leaves.
export function DepartingProperties({ properties, who }: { properties: Properties; who?: string }) {
  const { goes, held, stays, removed, leaves_private_notes } = properties;
  // The copy leaves out a property that is rented.
  const rentedText = (code: string) =>
    `${code} tem uma locação em vigor. Por enquanto, ele não chega ${who ? "à conta do corretor" : "à sua conta"}`;
  return (
    <>
      {goes.total > 0 && (
        <Section title={who ? "Imóveis que saem da imobiliária" : "Imóveis que vão com você"}>
          <p className="text-sm">Vão com fotos, arquivos, autorização e histórico de preços.</p>
          <PropertyList
            list={goes}
            rentalText={(code) => `${rentedText(code)}. A imobiliária deixa de ver a locação.`}
          />
        </Section>
      )}
      {held.total > 0 && (
        <Section title="Imóveis que esperam">
          <p className="text-sm">
            Esperam porque um cliente ligado a eles está em um negócio retido.{" "}
            {who ? "Saem da imobiliária" : "Vão com você"} quando a retenção acabar. Até lá, ninguém pode mudar nada
            neles, e só o titular e os administradores os veem.
          </p>
          <PropertyList
            list={held}
            rentalText={(code) => `${rentedText(code)}, mesmo depois da retenção.`}
          />
        </Section>
      )}
      {stays.total > 0 && (
        <Section title="Imóveis que ficam">
          <p className="text-sm">
            Os imóveis da imobiliária ficam nela, com arquivos e autorização.{" "}
            {who
              ? "Ficam sem captador: depois, encontre estes imóveis em Imóveis, com o filtro “Sem captador”."
              : "Você deixa de ser o captador."}
          </p>
          <PropertyList list={stays} />
        </Section>
      )}
      {leaves_private_notes && <p className="text-sm">As anotações internas dos imóveis ficam na imobiliária.</p>}
      {removed > 0 && <p className="text-sm wrap-anywhere">{removedText(removed, who)}</p>}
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
