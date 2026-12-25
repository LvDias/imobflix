import type { ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { ConfirmItems } from "@/features/customers/shared/components/confirm-items";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { isRented, whileRented } from "@/features/customers/shared/components/erasure-status";

type Props = {
  request: ErasureRequest;
  // The request ended, or left the list, with the sheet open.
  isOver: boolean;
  formId: string;
  finish: (id: string, notice: string) => void;
};

export function ConfirmItemsForm({ request, isOver, formId, finish }: Props) {
  // The term is over: only an answer about a closed deal, or a rental in force, still holds it.
  const erasesNow = !request.waits_for_answer && !isRented(request);
  return (
    <ConfirmItems
      contactId={request.contact_id}
      intro={
        <>
          Pedido para apagar todos os dados do cliente{request.contact_name && `, ${request.contact_name}`}, feito em{" "}
          {formatDay(localDateTime(request.created_at).date)}. Desde então, mudou a lista do que será apagado nos imóveis.
        </>
      }
      effect={
        erasesNow ? (
          <strong className="font-semibold">
            Ao confirmar, todos os dados do cliente são apagados em seguida. Não dá para desfazer.
          </strong>
        ) : isRented(request) ? (
          whileRented
        ) : (
          "Falta também responder sobre o negócio fechado. Até lá, nada é apagado."
        )
      }
      erasesNow={erasesNow}
      unconfirmed="Não deu para confirmar se a conferência foi registrada. Confira no pedido antes de tentar de novo."
      isOver={isOver}
      formId={formId}
      onConfirmed={() =>
        finish(request.id, erasesNow ? "Confirmado. Os dados são apagados em seguida." : "Confirmado. Nada foi apagado ainda.")
      }
    />
  );
}
