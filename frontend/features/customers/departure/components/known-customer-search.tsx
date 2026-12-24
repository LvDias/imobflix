import { recordBrokerRequest, searchKnownCustomers, useMyDepartureWrites } from "../api/use-record";
import { CustomerSearch } from "./customer-search";

const unsureOf = (kind: string) =>
  `Não deu para confirmar se o pedido foi enviado. Pode enviar de novo${
    kind === "correction" ? " com as mesmas palavras" : ""
  }: o pedido não se repete.`;

// Who left passes on what a customer asked for. The page never says what the agency answered, nor where the customer is.
export function KnownCustomerSearch({ departureId }: { departureId: string }) {
  const { reload } = useMyDepartureWrites(departureId);
  return (
    <CustomerSearch
      title="Registrar pedido de um cliente"
      intro="Se um cliente que ficou na imobiliária, ou que você tinha removido, pedir para corrigir ou apagar os dados, registre aqui. A imobiliária recebe o aviso."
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
        unsureOf,
        record: (body) => recordBrokerRequest(departureId, contact_id, body),
        // This page already asks about that customer, and may have been read before.
        onRefused: reload,
      })}
    />
  );
}
