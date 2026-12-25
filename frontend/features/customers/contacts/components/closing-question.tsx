import { CircleHelp, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { businessDate } from "@/components/shared/business-date";
import { StatusBadge } from "@/components/shared/status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import type { ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { MemberName } from "@/features/customers/shared/components/member-name";
import { useCurrentUser } from "@/lib/session";
import type { ActOnErasure } from "./erasure-request";

function waitingFor(since: string) {
  const { date } = localDateTime(since);
  const days = (Date.parse(businessDate()) - Date.parse(date)) / 86_400_000;
  if (days < 1) return "Espera desde hoje.";
  return `Espera desde ${formatDay(date)}, há ${days} ${days === 1 ? "dia" : "dias"}.`;
}

function Block({ warning, children }: { warning?: boolean; children: React.ReactNode }) {
  return (
    <Alert role="presentation">
      <CircleHelp className={warning ? "text-warning!" : undefined} aria-hidden />
      <AlertDescription className="w-full max-w-none min-w-0 justify-items-stretch gap-3 text-foreground">{children}</AlertDescription>
    </Alert>
  );
}

const late = (
  <>
    <span className="sr-only">,</span>{" "}
    <StatusBadge status={{ label: "Atrasado", icon: TriangleAlert, tone: "warning" }} />
  </>
);

// The request waits because more would leave than what was confirmed. The API tells only who can answer.
export function ItemsQuestion({ request, onAct }: { request: ErasureRequest; onAct: ActOnErasure }) {
  const { contact_name, is_late, items_waiting_since, waits_for_answer } = request;
  if (request.status !== "open" || !items_waiting_since) return null;
  return (
    <Block warning>
      <h3 className="flex flex-wrap items-center gap-x-2 gap-y-1 font-semibold wrap-anywhere">
        O que será apagado{contact_name && ` de ${contact_name}`} mudou. Confira para continuar.
        {/* With both waiting, it may be the other one that is late. */}
        {is_late && !waits_for_answer && late}
      </h3>
      <p>Enquanto ninguém conferir, nada é apagado. {waitingFor(items_waiting_since)}</p>
      <Button
        className="h-11 w-full md:h-9 md:w-auto md:justify-self-start"
        onClick={(event) => onAct("confirm", request, event.currentTarget)}
      >
        Conferir
      </Button>
    </Block>
  );
}

// Whether a deal closed after the request keeps the data. Only owner and admin learn about the deal.
export function ClosingQuestion({ request, onAct }: { request: ErasureRequest; onAct: ActOnErasure }) {
  const { data: user } = useCurrentUser();
  // The customer may be only the owner of the property of the deal.
  const { canRead: canReadProperties } = usePropertyAccess();
  const { can_answer_closing, can_contest, closings, is_late, nobody_can_answer, refused_at, refused_by_id, waiting_since } =
    request;
  if (request.status !== "open") return null;
  const answer = (label: string, variant: "default" | "outline") => (
    <Button
      variant={variant}
      className="h-11 w-full md:h-9 md:w-auto md:justify-self-start"
      onClick={(event) => onAct("answer", request, event.currentTarget)}
    >
      {label}
    </Button>
  );

  if (can_answer_closing && refused_at) {
    return (
      <Block>
        <p>
          <strong className="font-semibold">
            <MemberName id={refused_by_id ?? ""} /> respondeu Não em {formatDay(localDateTime(refused_at).date)}.
          </strong>{" "}
          O negócio fechado não guarda os dados.
        </p>
        {answer("Mudar para Sim", "outline")}
      </Block>
    );
  }
  if (can_answer_closing) {
    const count = closings.filter(({ is_confirmed }) => !is_confirmed).length;
    return (
      <Block warning>
        <h3 className="flex flex-wrap items-center gap-x-2 gap-y-1 font-semibold">
          Este pedido espera a sua resposta
          {is_late && late}
        </h3>
        <p>
          {canReadProperties
            ? count === 1
              ? "Um negócio foi fechado depois do pedido, e o cliente participou dele ou era proprietário do imóvel."
              : `${count} negócios foram fechados depois do pedido, e o cliente participou deles ou era proprietário dos imóveis.`
            : `${count === 1 ? "Um negócio foi fechado" : `${count} negócios foram fechados`} com o cliente depois do pedido.`}{" "}
          A conta guarda os dados por causa disso?
        </p>
        <p>Enquanto ninguém responder, nada é apagado.{waiting_since && ` ${waitingFor(waiting_since)}`}</p>
        {answer("Responder", "default")}
      </Block>
    );
  }
  if (nobody_can_answer) {
    return (
      <Block warning>
        <p>
          <strong className="font-semibold">
            Ninguém pode responder a este pedido. Convide outro administrador.
          </strong>{" "}
          Enquanto isso, nada é apagado.
        </p>
        {user?.workspace?.permissions.includes("member:write") && (
          <Link
            href="/configuracoes/membros"
            className="inline-flex min-h-11 items-center justify-self-start text-primary underline md:min-h-0"
          >
            Ir para Membros
          </Link>
        )}
      </Block>
    );
  }
  if (!request.waits_for_answer) return null;
  return (
    <Block>
      <p>
        O pedido espera uma decisão da conta. Até lá, nada é apagado.
        {can_contest && " O seu prazo para contestar não muda."}
      </p>
    </Block>
  );
}
