import { formatDay } from "@/features/customers/shared/components/dates";
import { recordCustomerRequest, searchDepartedCustomers, type FoundCustomer } from "../api/use-record";
import { CustomerSearch } from "./customer-search";

const brokerOf = ({ broker_name }: FoundCustomer) => broker_name ?? "o corretor";
const whereTheyWent = (customer: FoundCustomer) =>
  `Os dados foram para ${brokerOf(customer)} em ${formatDay(customer.left_on)}.`;

const unsureOf = (kind: string) =>
  `Não deu para confirmar se o pedido foi registrado. ${
    kind === "erasure"
      ? "Procure o número de novo: se o cliente não aparecer, o pedido foi registrado."
      : "Pode enviar de novo com as mesmas palavras: o pedido não se repete."
  }`;

// The answer is all that the agency learns: nothing here depends on whether the customer arrived or waits.
export function DepartedCustomerSearch() {
  return (
    <CustomerSearch
      title="Procurar cliente que saiu"
      intro="Use quando a própria pessoa pedir para corrigir ou apagar os dados dela. A busca fica registrada."
      nobody="Nenhum cliente que saiu tem este número."
      recordedText="Pedido registrado. O corretor responde na página da saída dele."
      search={searchDepartedCustomers}
      textOf={whereTheyWent}
      labelOf={(customer) => `cliente que saiu com ${brokerOf(customer)} em ${formatDay(customer.left_on)}`}
      requestOf={(customer) => ({
        intro: whereTheyWent(customer),
        noteHelp: `Não escreva o dado novo: ${brokerOf(customer)} fala com o cliente.`,
        unsureOf,
        record: (body) => recordCustomerRequest(customer, body),
        erases: (
          <>
            A cópia que ficou na imobiliária é apagada, menos o que um negócio fechado exige.{" "}
            <strong className="font-semibold">Não dá para desfazer.</strong> O corretor também recebe o pedido, sobre a
            cópia dele.
          </>
        ),
      })}
    />
  );
}
