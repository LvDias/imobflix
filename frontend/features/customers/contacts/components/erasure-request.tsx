import { CalendarClock, CircleCheck, CircleX, FileX } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { useRemovalLanding } from "@/components/shared/focus-next";
import { lastingNotice, saidDoubt } from "@/components/shared/lasting-notice";
import { answered, doneOrThrow } from "@/components/shared/lost-write";
import { Button } from "@/components/ui/button";
import {
  erasureDocumentAddress,
  useErasureWrites,
  type ErasureRequest,
} from "@/features/customers/shared/api/use-erasures";
import { useCurrentMember } from "@/features/customers/shared/api/use-members";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { ErasureStatus } from "@/features/customers/shared/components/erasure-status";
import { MemberName } from "@/features/customers/shared/components/member-name";
import { useFileTab } from "@/features/customers/shared/components/use-file-tab";
import { isCancelled } from "../api/erasure-cancelled";

const day = (instant: string) => formatDay(localDateTime(instant).date);
const buttonClass = "h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto";

type Props = { request: ErasureRequest };
export type ErasureAction = "contest" | "attach" | "answer" | "confirm";
export type ActOnErasure = (action: ErasureAction, request: ErasureRequest, opener: HTMLElement) => void;

export const erasureIcons = { open: CalendarClock, applied: CircleCheck, cancelled: CircleX, fallen: FileX };

function Ending({ request: { status, closed_at, closed_by_id, attach_until, is_only_agency_copy } }: Props) {
  const on = closed_at ? ` em ${day(closed_at)}` : "";
  if (status === "applied" && is_only_agency_copy) {
    return <p>A cópia que ficou na imobiliária foi apagada{on}. O cliente tinha saído com um corretor.</p>;
  }
  if (status === "applied") return <p>Dados apagados{on}.</p>;
  if (status === "cancelled") {
    // Without a name it may be the system or a customer the reader no longer sees: the API does not tell them apart.
    return <p>Cancelado{closed_by_id && <> por <MemberName id={closed_by_id} /></>}{on}. Nada foi apagado.</p>;
  }
  return (
    <p>
      Encerrado{on}, porque o pedido escrito não foi anexado
      {attach_until && ` até ${formatDay(attach_until)}`}. Nada foi apagado.
    </p>
  );
}

export function ErasureDetails({ request }: Props) {
  const reader = useCurrentMember();
  return (
    <div className="space-y-2 wrap-anywhere">
      <p>
        <MemberName id={request.requested_by_id} /> pediu em {day(request.created_at)}.
      </p>
      {request.status === "open" ? (
        <ErasureStatus request={request} isBroker={reader.id === request.broker_id} />
      ) : (
        <Ending request={request} />
      )}
      {request.reason && <p className="whitespace-pre-wrap">Motivo: {request.reason}</p>}
      {request.contest_reason && (
        <p className="whitespace-pre-wrap">Motivo da contestação: {request.contest_reason}</p>
      )}
    </div>
  );
}

export function ErasureActions({ request, onAct }: Props & { onAct: ActOnErasure }) {
  const act = (action: ErasureAction) => (event: React.MouseEvent<HTMLButtonElement>) =>
    onAct(action, request, event.currentTarget);
  return (
    <>
      {request.can_contest && (
        <Button className={buttonClass} onClick={act("contest")}>
          Contestar
        </Button>
      )}
      {request.can_attach && (
        <Button variant={request.contested_at ? "default" : "outline"} className={buttonClass} onClick={act("attach")}>
          Anexar pedido escrito
        </Button>
      )}
      {request.can_open_document && <OpenDocument request={request} />}
      {request.can_cancel && <CancelRequest request={request} />}
    </>
  );
}

function OpenDocument({ request }: Props) {
  const { readAgain } = useErasureWrites();
  const { opening, open } = useFileTab(() => erasureDocumentAddress(request.id), readAgain);
  return (
    <div className="space-y-1">
      <Button variant="outline" className={buttonClass} aria-disabled={opening} onClick={open}>
        {opening ? "Abrindo…" : "Abrir pedido escrito"}{" "}
        <span className="sr-only">(nova aba)</span>
      </Button>
      <p className="text-muted-foreground">Cada abertura fica registrada.</p>
    </div>
  );
}

function CancelRequest({ request }: Props) {
  const { cancel } = useErasureWrites();
  const [pending, setPending] = useState(false);
  // The button leaves with the request.
  const landingRef = useRemovalLanding();

  async function confirm() {
    landingRef.current = document.querySelector("h1");
    setPending(true);
    const key = `cancel-erasure-${request.id}`;
    try {
      await answered(key, doneOrThrow(cancel(request.id), (signal) => isCancelled(request, signal)));
      toast.success("Pedido cancelado. Nada foi apagado.");
    } catch (error) {
      // Never the name: the system also cancels, when the data of the customer were already erased another way.
      const what = `o pedido de ${day(request.created_at)} para apagar dados foi cancelado`;
      if (saidDoubt(error, key, what, "confira em Pedidos para apagar dados antes de repetir")) return setPending(false);
      if (error instanceof Error) toast.error(failureText(error), lastingNotice);
    }
    setPending(false);
  }

  return (
    <ConfirmDialog
      trigger={
        <Button
          variant="outline"
          className={buttonClass}
          aria-disabled={pending}
          onClick={(event) => {
            if (pending) event.preventDefault();
          }}
        >
          {pending ? "Cancelando…" : "Cancelar pedido"}
        </Button>
      }
      title="Cancelar o pedido?"
      description="Nada será apagado. Para apagar depois, é preciso fazer outro pedido, com um novo prazo."
      confirmLabel="Cancelar pedido"
      cancelLabel="Voltar"
      destructive={false}
      onConfirm={() => void confirm()}
      headingRef={landingRef}
    />
  );
}
