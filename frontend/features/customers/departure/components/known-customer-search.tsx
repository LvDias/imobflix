import { recordBrokerRequest, searchKnownCustomers, useMyDepartureWrites } from "../api/use-record";
import { CustomerSearch } from "./customer-search";
import { Section } from "./held-deals";

const unsureOf = (kind: string) =>
  `Não deu para confirmar se o pedido foi enviado. Pode enviar de novo${
    kind === "correction" ? " com as mesmas palavras" : ""
  }: o pedido não se repete.`;

// Who left passes on what a customer asked for. The page never says what the agency answered, nor where the customer is.
export function KnownCustomerSearch({ departureId }: { departureId: string }) {
  const { reload } = useMyDepartureWrites(departureId);
  return (
    <Section title="Registrar pedido de um cliente">
      <CustomerSearch
        intro="Se um cliente que você trouxe pedir para corrigir ou apagar os dados que estão na imobiliária, registre aqui. Ela recebe o aviso."
        nobody="Nenhum cliente seu tem este número."
        recordedText={
          <>
            Pedido enviado à imobiliária.{" "}
            <strong className="font-semibold">
              Este pedido é só para a imobiliária. Se os dados deste cliente vierem para a sua conta, apague lá também.
            </strong>
          </>
        }
        search={({ number }) => searchKnownCustomers(departureId, number)}
        textOf={({ name }) => name}
        labelOf={({ name }) => name}
        requestOf={({ contact_id, name }) => ({
          intro: `Cliente: ${name}. A imobiliária recebe o pedido e decide.`,
          noteHelp: "Não escreva o dado novo: a imobiliária fala com o cliente.",
          // The same for every customer: it must not tell whether the agency still has this one.
          erasureNotice:
            "Assim que você registrar, mesmo que a imobiliária recuse, o que ainda falta chegar à sua conta dos negócios deste cliente vai sem as anotações e sem os arquivos que não dizem de qual cliente são, porque podem ter dados dele. Não dá para desfazer.",
          unsureOf,
          record: (body) => recordBrokerRequest(departureId, contact_id, body),
          // This page already asks about that customer, and may have been read before.
          onRefused: reload,
        })}
      />
    </Section>
  );
}
