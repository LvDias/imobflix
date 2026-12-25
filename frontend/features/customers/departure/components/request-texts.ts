import { erasedItem } from "@/features/customers/shared/components/erasure-status";
import type { CustomerRequest } from "../api/use-record";

export const unsureAnswer = "Não deu para confirmar se a resposta foi enviada. Confira no pedido antes de tentar de novo.";

export const requestHeadingId = (id: string) => `pedido-de-cliente-${id}`;

export const isOneItem = ({ block, document_kind }: CustomerRequest) => Boolean(block || document_kind);
// Still in the agency, which reads the answer.
export const isInAgency = ({ is_held, was_removed }: CustomerRequest) => is_held || was_removed;

// "os dados", or the only item that was asked for.
export const whatIsErased = (request: CustomerRequest) =>
  isOneItem(request)
    ? erasedItem({ block: request.block, document_kind: request.document_kind, document_id: request.document_kind })
    : "os dados";

// Once it is answered, the API no longer says who asked.
export const whoAsked = ({ customer_name }: CustomerRequest) => customer_name ?? "um cliente";
