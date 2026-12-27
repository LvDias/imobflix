"use client";

import Link from "next/link";
import { Ban, CircleAlert, Undo2 } from "lucide-react";
import { cn } from "cn";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Money } from "@/components/shared/money-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCurrentUser } from "@/lib/session";
import { useMediaQuery } from "@/lib/use-media-query";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { shownDate } from "../../shared/periods";
import {
  discardCommission,
  isInBook,
  removeCommissionPartner,
  resolveCommission,
  restoreCommission,
  undoCommissionPartnerSettlement,
  type Commission,
} from "../api/commissions";
import {
  closedAgain,
  cameDifferent,
  closedOnText,
  dealName,
  passingText,
  receivedText,
  removalOfPartner,
  shownPercentage,
} from "../texts";
import type { ShowFrom } from "./commission-sheet";
import { useReviewStep, type ReviewStep } from "./use-review-step";

type Shows = { onReview?: ShowFrom; onPartner: ShowFrom; onPassOn: ShowFrom };
type RowProps = Shows & { commission: Commission; headingRef: HeadingRef };
type Take = ReturnType<typeof useReviewStep>["take"];

export const actionClass = "h-11 max-md:w-full md:h-9 aria-disabled:opacity-50";

export function CommissionList({
  commissions,
  caption,
  ...props
}: Omit<RowProps, "commission"> & { commissions: Commission[]; caption: string }) {
  const wide = useMediaQuery("(min-width: 768px)");
  if (!wide) {
    return (
      <ul className="space-y-3">
        {commissions.map((commission) => (
          <CommissionCard key={commission.id} {...props} commission={commission} />
        ))}
      </ul>
    );
  }
  return (
    <div className="rounded-xl border bg-card">
      <Table>
        <TableCaption className="sr-only">{caption}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead className="pl-4">Negócio</TableHead>
            <TableHead className="text-right">Valor</TableHead>
            <TableHead className="pr-4">
              <span className="sr-only">Ações</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {commissions.map((commission) => (
            <CommissionRow key={commission.id} {...props} commission={commission} />
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

function CommissionCard({ commission, ...props }: RowProps) {
  const { rowRef, take, pending } = useReviewStep<HTMLLIElement>(props.headingRef);
  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 rounded-xl border bg-card p-4 text-sm">
      <div className="space-y-1">
        <DealName commission={commission} />
        <Details commission={commission} />
        <PartnerDetails commission={commission} />
      </div>
      <Amounts commission={commission} />
      <div className="flex flex-col gap-2 empty:hidden">
        <Actions {...props} commission={commission} rowRef={rowRef} take={take} pending={pending} />
      </div>
    </li>
  );
}

function CommissionRow({ commission, ...props }: RowProps) {
  const { rowRef, take, pending } = useReviewStep<HTMLTableRowElement>(props.headingRef);
  return (
    <TableRow ref={rowRef} tabIndex={-1}>
      <TableCell className="space-y-1 py-3 pl-4 align-top whitespace-normal">
        <DealName commission={commission} />
        <Details commission={commission} />
        <PartnerDetails commission={commission} />
      </TableCell>
      <TableCell className="py-3 text-right align-top">
        <Amounts commission={commission} />
      </TableCell>
      <TableCell className="w-px py-3 pr-4 align-top">
        <div
          className={cn(
            "flex flex-col items-stretch gap-2 empty:hidden",
            commission.status === "to_review" && "xl:flex-row xl:justify-end",
          )}
        >
          <Actions {...props} commission={commission} rowRef={rowRef} take={take} pending={pending} />
        </div>
      </TableCell>
    </TableRow>
  );
}

function DealName({ commission }: { commission: Commission }) {
  const { data: user } = useCurrentUser();
  const name = dealName(commission);
  if (!commission.deal.can_open || !user?.workspace?.permissions.includes("customer:read")) {
    return <p className="font-semibold wrap-anywhere">{name}</p>;
  }
  return (
    <Link
      href={`/negocios/${commission.deal.id}`}
      className="inline-flex min-h-11 items-center font-semibold wrap-anywhere text-primary underline md:min-h-6"
    >
      {name}
    </Link>
  );
}

function Details({ commission }: { commission: Commission }) {
  const { status, issue_reason, has_other_issue, book, amount, reviewed_on, reopened_on, resolved_on } = commission;
  const closedOn = closedOnText(commission);
  const muted = "text-muted-foreground tabular-nums";
  switch (status) {
    case "to_review":
      return (
        <>
          {closedOn && <p className={muted}>{closedOn}</p>}
          {has_other_issue && <p>{closedAgain}</p>}
        </>
      );
    case "issue": {
      const linked = issue_reason === "transfer";
      const passedOn = issue_reason === "passed_on";
      return (
        <>
          <p className="flex items-start gap-1.5 font-semibold">
            <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
            {linked && "Negócio reaberto com parcela ligada a uma transferência"}
            {passedOn && "Negócio reaberto depois do repasse ao parceiro"}
            {!linked && !passedOn && "Negócio reaberto depois do recebimento"}
          </p>
          <p className="text-muted-foreground">
            {linked
              ? "Nada foi alterado, porque uma parcela está ligada a uma transferência. Desfaça a ligação, decida o que fazer com os lançamentos e marque como resolvida."
              : "Nada foi alterado. Decida o que fazer com os lançamentos e marque como resolvida."}
          </p>
        </>
      );
    }
    case "confirmed":
    case "resolved":
      return (
        <>
          {book && <p className="wrap-anywhere">Livro: {book.name}</p>}
          <p className={muted}>{receivedText(commission)}</p>
          {resolved_on && <p className={muted}>Negócio reaberto. Pendência resolvida em {shownDate(resolved_on)}.</p>}
        </>
      );
    case "discarded":
      return (
        <>
          <StatusBadge status={{ label: "Descartada", icon: Ban, tone: "muted" }} />
          {reviewed_on && <p className={muted}>Descartada em {shownDate(reviewed_on)}.</p>}
        </>
      );
    case "reopened":
      return (
        <>
          <StatusBadge status={{ label: "Negócio reaberto", icon: Undo2, tone: "muted" }} />
          <p className={muted}>
            {reopened_on && `O negócio foi reaberto em ${shownDate(reopened_on)}.`}
            {typeof amount === "number" && " Os lançamentos passaram para Cancelado."}
          </p>
        </>
      );
  }
}

function PartnerDetails({ commission: { partner } }: { commission: Commission }) {
  if (!partner) return null;
  return (
    <>
      <p className="wrap-anywhere">
        Parceiro: {partner.name}, CRECI-{partner.creci_state} {partner.creci}
      </p>
      <p className="text-muted-foreground tabular-nums">{passingText(partner)}</p>
    </>
  );
}

function PartnerAmounts({ commission }: { commission: Commission }) {
  const { partner } = commission;
  if (!partner || partner.status === "cancelled") return null;
  return (
    <>
      <p>
        Parte do parceiro: <Money cents={partner.share} className="font-semibold md:block" />
      </p>
      <p>
        Sua parte: <Money cents={partner.own} className="font-semibold md:block" />
      </p>
      {cameDifferent(commission) && (
        <p className="text-muted-foreground whitespace-normal">“Sua parte” é sobre o valor confirmado, não sobre o recebido.</p>
      )}
    </>
  );
}

function Amounts({ commission }: { commission: Commission }) {
  const { status, issue_reason, fee, fee_percentage, sale_value, amount, entries } = commission;
  if (status === "issue") {
    return (
      <div className="space-y-1">
        {issue_reason !== "transfer" && (
          <p>
            Já recebido: <Money cents={entries.received} className="font-semibold md:block" />
          </p>
        )}
        <p>
          Ainda aguardando: <Money cents={entries.pending} className="font-semibold md:block" />
        </p>
        <PartnerAmounts commission={commission} />
      </div>
    );
  }
  return (
    <div className="space-y-1">
      <p className="text-base font-semibold md:text-sm">
        <Money cents={amount ?? fee} />
      </p>
      {(status === "confirmed" || status === "resolved") && cameDifferent(commission) && (
        <p>
          Recebido: <Money cents={entries.received} className="font-semibold md:block" />
        </p>
      )}
      <PartnerAmounts commission={commission} />
      {status === "to_review" && (
        <p className="text-muted-foreground tabular-nums">
          {shownPercentage(fee_percentage)} de <Money cents={sale_value} />
        </p>
      )}
    </div>
  );
}

const steps = {
  discard: { send: ({ id }: Commission) => discardCommission(id), done: "Comissão descartada.", was: "foi descartada" },
  resolve: { send: ({ id }: Commission) => resolveCommission(id), done: "Pendência resolvida.", was: "foi marcada como resolvida" },
  restore: { send: ({ id }: Commission) => restoreCommission(id), done: "Comissão de volta em A revisar.", was: "foi restaurada" },
  undoPassing: { send: undoCommissionPartnerSettlement, done: "Repasse desfeito.", was: "teve o repasse desfeito" },
  removePartner: { send: removeCommissionPartner, done: removalOfPartner.done, was: "ficou sem o parceiro" },
};

const stepOf = (commission: Commission, name: keyof typeof steps): ReviewStep => {
  const { id, closed_on } = commission;
  const { send, done, was } = steps[name];
  const what = `a comissão do negócio fechado em ${shownDate(closed_on)} ${was}`;
  return { run: () => send(commission), done, key: `${name}-${id}`, what };
};

// Until the list is read again the step would be sent once more, or be lost: the button says that it waits, and asks nothing.
export function StepButton({
  label,
  pending,
  onClick,
  children,
  ...props
}: Omit<React.ComponentProps<typeof Button>, "aria-label"> & { label: string; pending: boolean }) {
  return (
    <Button
      {...props}
      className={actionClass}
      aria-label={pending ? `Aguarde… ${label}` : label}
      aria-disabled={pending}
      onClick={(event) => {
        if (!pending) onClick?.(event);
      }}
    >
      {pending ? "Aguarde…" : children}
    </Button>
  );
}

// `rowRef`: a question whose row stays gives the focus back to it, and not to the heading, when its button left.
type ActionProps = RowProps & { rowRef: React.RefObject<HTMLElement | null>; take: Take; pending: boolean };

function PartnerActions({ commission, rowRef, onPartner, onPassOn, take, pending }: ActionProps) {
  const { partner } = commission;
  const name = dealName(commission);
  if (!isInBook(commission)) return null;
  if (partner?.status === "settled") {
    return (
      <ConfirmDialog
        trigger={
          <StepButton variant="outline" label={`Desfazer repasse de ${name}`} pending={pending}>
            Desfazer repasse
          </StepButton>
        }
        title="Desfazer o repasse?"
        description="O valor volta para A repassar. O dinheiro que você já pagou não muda."
        confirmLabel="Desfazer repasse"
        onConfirm={() => void take(stepOf(commission, "undoPassing"))}
        headingRef={rowRef}
      />
    );
  }
  const partnerLabel = partner ? "Mudar parceiro" : "Dividir com parceiro";
  return (
    <>
      {partner && (
        <Button
          variant="outline"
          className={actionClass}
          aria-label={`Marcar como repassado: ${name}`}
          onClick={(event) => onPassOn(event.currentTarget, commission)}
        >
          Marcar como repassado
        </Button>
      )}
      <Button
        variant="outline"
        className={actionClass}
        aria-label={`${partnerLabel}: ${name}`}
        onClick={(event) => onPartner(event.currentTarget, commission)}
      >
        {partnerLabel}
      </Button>
    </>
  );
}

function Actions(props: ActionProps) {
  const { commission, headingRef, rowRef, onReview, take, pending } = props;
  const { href } = useFinanceAddress();
  const { id, status, book } = commission;
  const name = dealName(commission);
  const entriesLink = book && (
    <Button asChild variant="outline" className={actionClass}>
      <Link
        href={href("/financeiro/lancamentos", { livro: book.id, comissao: id })}
        aria-label={`Ver lançamentos de ${name}`}
      >
        Ver lançamentos
      </Link>
    </Button>
  );
  switch (status) {
    case "to_review":
      return (
        <>
          {onReview && (
            <Button
              className={actionClass}
              aria-label={`Revisar ${name}`}
              onClick={(event) => onReview(event.currentTarget, commission)}
            >
              Revisar
            </Button>
          )}
          <ConfirmDialog
            trigger={
              <StepButton variant="outline" label={`Descartar ${name}`} pending={pending}>
                Descartar
              </StepButton>
            }
            title="Descartar a comissão?"
            description="Ela não entra no financeiro. O negócio não muda. Você pode restaurar em Encerradas."
            confirmLabel="Descartar comissão"
            onConfirm={() => void take(stepOf(commission, "discard"))}
            headingRef={headingRef}
          />
        </>
      );
    case "issue":
      return (
        <>
          {entriesLink}
          <ConfirmDialog
            trigger={
              <StepButton label={`Marcar como resolvida: ${name}`} pending={pending}>
                Marcar como resolvida
              </StepButton>
            }
            title="Marcar como resolvida?"
            description="Os lançamentos ficam como estão agora."
            confirmLabel="Marcar como resolvida"
            destructive={false}
            onConfirm={() => void take(stepOf(commission, "resolve"))}
            headingRef={headingRef}
          />
          <PartnerActions {...props} />
        </>
      );
    case "confirmed":
    case "resolved":
      return (
        <>
          {entriesLink}
          <PartnerActions {...props} />
        </>
      );
    case "discarded":
      return (
        <StepButton
          variant="outline"
          label={`Restaurar ${name}`}
          pending={pending}
          onClick={() => void take(stepOf(commission, "restore"))}
        >
          Restaurar
        </StepButton>
      );
    case "reopened":
      return (
        commission.partner && (
          <ConfirmDialog
            trigger={
              <StepButton variant="outline" label={`Tirar parceiro de ${name}`} pending={pending}>
                {removalOfPartner.label}
              </StepButton>
            }
            title={removalOfPartner.title}
            description={removalOfPartner.description}
            confirmLabel={removalOfPartner.confirmLabel}
            onConfirm={() => void take(stepOf(commission, "removePartner"))}
            headingRef={rowRef}
          />
        )
      );
  }
}
