import { businessDate } from "@/components/shared/business-date";
import { useCurrentUser } from "@/lib/session";
import type { ErasureRequest } from "../api/use-erasures";
import { formatDay, localDateTime } from "./dates";
import { documentKindLabels } from "./document-upload";
import { MemberName } from "./member-name";

const items: Record<NonNullable<ErasureRequest["block"]>, string> = {
  name: "nome",
  whatsapp: "WhatsApp",
  email: "e-mail",
  document: "CPF ou CNPJ",
  rg: "RG",
  address: "endereço",
  birth_date: "nascimento",
  marital_status: "estado civil",
  profession: "profissão",
};

export const erasureHeadingId = (id: string) => `pedido-${id}`;

export function erasedItem({
  block,
  document_id,
  document_kind,
}: Pick<ErasureRequest, "block" | "document_id" | "document_kind">) {
  if (block) return items[block];
  if (!document_id) return "todos os dados do cliente";
  return document_kind ? `um arquivo (${documentKindLabels[document_kind]})` : "um arquivo";
}

const day = (instant: string) => formatDay(localDateTime(instant).date);

type Props = { request: ErasureRequest; isBroker: boolean };

// It has no date, and comes also before the term is over: no other text may promise that the data will be erased.
export const isRented = ({ kept_by }: ErasureRequest) => kept_by === "rental_in_force";
export const whileRented = "Uma locação em vigor guarda estes dados. Nada é apagado enquanto ela durar.";

const keepers = { deal: "Um negócio fechado", ended_rental: "Uma locação encerrada", rental_in_force: "Uma locação em vigor" };

// What happens to an open request, and until when. Every date comes from the API.
export function ErasureStatus(props: Props) {
  const { request } = props;
  if (!isRented(request)) {
    return (
      <>
        {/* A closed deal or rental says until when it keeps them. */}
        {request.waits_for_property_copy && !request.retained_until && <WaitsForCopy request={request} />}
        <Term {...props} />
      </>
    );
  }
  return (
    <>
      <p>{whileRented}</p>
      <Term {...props} />
    </>
  );
}

export const copyMayTake = "Pode demorar se o imóvel tiver uma locação em vigor.";

// Without a name: the property may have left with another broker, and not with the one of this customer.
function WaitsForCopy({ request }: Pick<Props, "request">) {
  const { waits_for_answer, items_waiting_since, contested_at, attached_at } = request;
  const asksSomething = waits_for_answer || items_waiting_since || (contested_at && !attached_at);
  return (
    <p>
      Este pedido espera. A imobiliária guarda a única cópia de um imóvel que saiu com um corretor. Os dados são apagados
      depois que a cópia para o corretor for feita. {copyMayTake}
      {!asksSomething && " Você não precisa fazer nada."}
    </p>
  );
}

function Term({ request, isBroker }: Props) {
  const { contested_at, attached_at, attached_by_id, attach_until, contest_until, retained_until, can_contest, waits_for_answer, items_waiting_since } =
    request;
  const today = businessDate();
  const broker = <MemberName id={request.broker_id} />;
  const contestDay = formatDay(contest_until);

  const rented = isRented(request);
  // It has no date: nothing here may promise when.
  const waits = rented || request.waits_for_property_copy;
  const manages = useCurrentUser().data?.workspace?.permissions.includes("customer:manage");
  // The API does not tell the others what keeps the data, not even that something does: no text may promise the erasure.
  const isToldWhy = manages && !isBroker;

  if (retained_until) {
    if (rented) return null;
    return (
      <p>
        {request.kept_by ? `${keepers[request.kept_by]} guarda estes dados.` : "A conta ainda precisa guardar estes dados."}{" "}
        Eles só podem ser apagados a partir de {formatDay(retained_until)}.
      </p>
    );
  }
  // The customer left with the broker: nobody contests or attaches any more. A closing still waits for its answer.
  if (request.is_only_agency_copy) {
    return (
      <p>
        O cliente saiu com {broker}. Este pedido apaga só a cópia que ficou na imobiliária.
      </p>
    );
  }
  const contested = contested_at && <>{isBroker ? "Você" : broker} contestou em {day(contested_at)}.</>;
  if (contested && !attached_at) {
    if (!attach_until || attach_until < today) {
      return <p>{contested} O prazo para anexar terminou. O pedido vai ser encerrado, e nada será apagado.</p>;
    }
    const attachDay = formatDay(attach_until);
    return isBroker ? (
      <p>
        {contested} A imobiliária pode anexar o pedido escrito da pessoa até o fim do dia {attachDay}. Se não anexar,
        nada é apagado.
      </p>
    ) : (
      <p>
        {contested}{" "}
        <strong className="font-semibold">
          Anexe o pedido escrito da pessoa até o fim do dia {attachDay}, ou cancele.
        </strong>{" "}
        Sem o documento, o pedido termina e nada é apagado.
      </p>
    );
  }
  if (contest_until < today && !can_contest) {
    if (waits_for_answer || items_waiting_since || waits) return null;
    return (
      <p>
        O prazo terminou. Os dados{" "}
        {isToldWhy ? "serão apagados em breve." : "são apagados quando nada mais obrigar a guardá-los."}
      </p>
    );
  }

  const attacher = attached_by_id ? <> por <MemberName id={attached_by_id} /></> : null;
  if (contested && attached_at) {
    return (
      <p>
        {contested} O pedido escrito foi anexado{attacher} em {day(attached_at)}.
        {!waits && ` Os dados são apagados depois de ${contestDay}, e não dá para desfazer.`}
      </p>
    );
  }
  return isBroker ? (
    <>
      <p>
        <strong className="font-semibold">Você pode contestar até o fim do dia {contestDay}.</strong>
        {!rented &&
          " Nada é apagado antes disso. Se não contestar, os dados são apagados depois dessa data, e não dá para desfazer."}
      </p>
      {attached_at && (
        <p>
          O pedido escrito da pessoa já foi anexado{attacher} em {day(attached_at)}.
          {!rented && " Com ele, os dados são apagados mesmo se você contestar."}
        </p>
      )}
      <p>Se você concorda, não precisa fazer nada. Você continua atendendo o cliente normalmente.</p>
    </>
  ) : (
    <>
      <p>
        {broker} pode contestar até o fim do dia {contestDay}.{!waits && " Nada é apagado antes disso."}
        {!waits && !attached_at && " Sem contestação, os dados são apagados depois dessa data."}
      </p>
      {attached_at && (
        <p>
          Pedido escrito anexado{attacher} em {day(attached_at)}.
          {!waits && ` Os dados são apagados depois de ${contestDay}, mesmo com contestação.`}
        </p>
      )}
    </>
  );
}
