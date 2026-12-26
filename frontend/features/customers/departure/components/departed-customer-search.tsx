import { useEffect, useRef, useState } from "react";
import { isValidDocument } from "@/components/shared/document-number";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { formatDay } from "@/features/customers/shared/components/dates";
import { recordCustomerRequest, searchDepartedCustomers, type FoundCustomer, type SearchedCustomer } from "../api/use-record";
import { CustomerSearch } from "./customer-search";
import { FoldedSection } from "./folded-section";

export const searchHash = "#procurar";

const brokerOf = ({ broker_name }: FoundCustomer) => broker_name ?? "o corretor";
const whereTheyWent = (customer: FoundCustomer) =>
  `Os dados foram para ${brokerOf(customer)} em ${formatDay(customer.left_on)}.`;

// The API asks for the name whenever the number may be a WhatsApp, so without one it was not.
function mayBeWhatsapp({ number, name }: SearchedCustomer) {
  const isDocument = isValidDocument("cpf", number) || isValidDocument("cnpj", number);
  return name.trim() !== "" && !(isDocument && !/^\d{2}9\d{8}$/.test(number.replace(/\D/g, "")));
}

const unsureOf = (kind: string) =>
  `Não deu para confirmar se o pedido foi registrado. ${
    kind === "erasure"
      ? "Procure de novo com os mesmos dados: se o cliente não aparecer, o pedido foi registrado."
      : "Pode enviar de novo com as mesmas palavras: o pedido não se repete."
  }`;

// The answer is all that the agency learns: nothing here depends on whether the customer arrived or waits.
export function DepartedCustomerSearch() {
  const { isOn } = usePropertyAccess();
  const [isOpen, setOpen] = useState(false);
  const headingRef = useRef<HTMLHeadingElement>(null);
  // Who comes from Clientes removidos wants only this. The focus opens it.
  useEffect(() => {
    if (window.location.hash === searchHash) headingRef.current?.focus();
  }, []);
  return (
    <FoldedSection
      title="Procurar cliente que saiu"
      summary="Quando a própria pessoa pedir para corrigir ou apagar os dados dela."
      isOpen={isOpen}
      onToggle={setOpen}
      ref={headingRef}
    >
      {/* Gone when closed, with the number that was typed and what it found. */}
      {isOpen && (
        <CustomerSearch
          intro="Use quando a própria pessoa pedir para corrigir ou apagar os dados dela. A busca fica registrada."
          nobody="Não encontramos um cliente que saiu com estes dados. Confira o nome e o número, ou procure pelo CPF ou CNPJ inteiro. Se não aparecer, peça ao corretor que atendia a pessoa para registrar o pedido na página da saída dele."
          numberHelp="Prefira o CPF ou CNPJ: mais de uma pessoa pode usar o mesmo WhatsApp."
          nameHelp="Obrigatório quando a busca é pelo WhatsApp, porque duas pessoas podem usar o mesmo número."
          recordedText="Pedido registrado. O corretor responde na página da saída dele."
          erasureRecordedText="Pedido registrado. A cópia da imobiliária não depende da resposta do corretor: ele responde só sobre a cópia dele."
          search={searchDepartedCustomers}
          textOf={whereTheyWent}
          labelOf={(customer) => `cliente que saiu com ${brokerOf(customer)} em ${formatDay(customer.left_on)}`}
          requestOf={(customer, searched) => ({
            intro: whereTheyWent(customer),
            noteHelp: `Não escreva o dado novo: ${brokerOf(customer)} fala com o cliente.`,
            unsureOf,
            record: (body) => recordCustomerRequest(customer, body),
            erases: (
              <>
                Ao registrar, a cópia que ficou na imobiliária é apagada, sem esperar a resposta do corretor. Se um negócio
                fechado{isOn && ", uma locação ou a cópia de um imóvel"} ainda precisar destes dados, eles ficam guardados
                por enquanto e são apagados depois.{" "}
                <strong className="font-semibold">Não dá para desfazer.</strong> O corretor recebe o mesmo pedido e responde
                só sobre a cópia dele.
                {mayBeWhatsapp(searched) && (
                  <span className="mt-2 block font-semibold">
                    Mais de uma pessoa pode usar este número. Procure antes pelo CPF ou CNPJ. Se não aparecer, confirme
                    com quem pediu o nome completo e o corretor que atendia: apagar a pessoa errada não tem volta.
                  </span>
                )}
              </>
            ),
          })}
        />
      )}
    </FoldedSection>
  );
}
