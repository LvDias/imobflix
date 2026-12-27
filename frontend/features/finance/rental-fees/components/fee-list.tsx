"use client";

import Link from "next/link";
import { CircleAlert } from "lucide-react";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { actionClass, StepButton } from "../../commissions/components/commission-list";
import { useReviewStep, type ReviewStep } from "../../commissions/components/use-review-step";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { shownDate } from "../../shared/periods";
import { answerRentalFee, type RentalFee, type RentalFeeAnswer } from "../api/rental-fees";
import { alreadyThere, changeText, feeName, feePlace, feeTitle } from "../texts";

type Props = {
  headingRef: HeadingRef;
  // Without a company book there is nothing to confirm into.
  onConfirm?: (trigger: HTMLElement, fee: RentalFee) => void;
};

export function FeeList({ fees, ...props }: Props & { fees: RentalFee[] }) {
  return (
    <ul className="space-y-3">
      {fees.map((fee) => (
        <FeeCard key={fee.id} {...props} fee={fee} />
      ))}
    </ul>
  );
}

function FeeCard({ fee, headingRef, onConfirm }: Props & { fee: RentalFee }) {
  const { rowRef, take, pending } = useReviewStep<HTMLLIElement>(headingRef, "Taxas de aluguel");
  const { status, amount, confirmed_amount, happened_on, book, entry_on } = fee;
  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 rounded-xl border bg-card p-4 text-sm">
      <div className="space-y-1">
        <h3 className="font-semibold">{feeTitle(fee)}</h3>
        <p className="wrap-anywhere">{feePlace(fee)}</p>
        {happened_on && <p className="text-muted-foreground tabular-nums">Recebida em {shownDate(happened_on)}</p>}
        {status === "issue" && (
          <>
            <p className="flex items-start gap-1.5 font-semibold">
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />O valor mudou na locação
            </p>
            <p className="tabular-nums">{changeText(fee)}</p>
            <p className="text-muted-foreground">O lançamento não mudou. Corrija ou exclua no livro e marque como resolvida.</p>
          </>
        )}
        {status === "confirmed" && (
          <p className="wrap-anywhere">{book ? `Livro: ${book.name}` : "Você disse que já estava no Financeiro."}</p>
        )}
        {status === "confirmed" && book && !entry_on && <p>O lançamento foi excluído no livro.</p>}
        {status === "discarded" && <p>Não entra no Financeiro.</p>}
      </div>
      {status !== "issue" && (
        <p className="text-base font-semibold">
          <Money cents={status === "confirmed" ? (confirmed_amount ?? amount) : amount} />
        </p>
      )}
      <div className="flex flex-col gap-2 empty:hidden md:flex-row md:flex-wrap">
        <Actions fee={fee} headingRef={headingRef} onConfirm={onConfirm} take={take} pending={pending} />
      </div>
    </li>
  );
}

const steps: Record<RentalFeeAnswer, { done: string; was: string }> = {
  discarded: { done: "Taxa descartada.", was: "foi descartada" },
  to_review: { done: "Taxa de volta em A revisar.", was: "foi restaurada" },
  already_recorded: { done: alreadyThere, was: "foi marcada como já lançada" },
  resolved: { done: "Pendência resolvida.", was: "foi marcada como resolvida" },
};

const stepOf = (fee: RentalFee, answer: RentalFeeAnswer): ReviewStep => ({
  run: () => answerRentalFee(fee, answer),
  done: steps[answer].done,
  key: `${answer}-${fee.id}`,
  what: `a ${feeTitle(fee).toLowerCase()} (${feePlace(fee)}) ${steps[answer].was}`,
});

function Actions({
  fee,
  headingRef,
  onConfirm,
  take,
  pending,
}: Props & { fee: RentalFee; take: ReturnType<typeof useReviewStep>["take"]; pending: boolean }) {
  const { href } = useFinanceAddress();
  const { status, book, entry_on } = fee;
  const name = feeName(fee);
  const answer = (next: RentalFeeAnswer) => void take(stepOf(fee, next));
  const [year, month] = entry_on?.split("-") ?? [];
  const entriesLink = book && (
    <Button asChild variant="outline" className={actionClass}>
      <Link
        href={href("/financeiro/lancamentos", { livro: book.id, ...(entry_on && { ano: year, mes: String(Number(month)) }) })}
        aria-label={`Ver lançamentos: ${name}`}
      >
        Ver lançamentos
      </Link>
    </Button>
  );
  const restore = (
    <StepButton variant="outline" label={`Restaurar: ${name}`} pending={pending} onClick={() => answer("to_review")}>
      Restaurar
    </StepButton>
  );
  switch (status) {
    case "to_review":
      return (
        <>
          {onConfirm && (
            <Button
              className={actionClass}
              aria-label={`Confirmar: ${name}`}
              onClick={(event) => onConfirm(event.currentTarget, fee)}
            >
              Confirmar
            </Button>
          )}
          <ConfirmDialog
            trigger={
              <StepButton variant="outline" label={`Já está no Financeiro: ${name}`} pending={pending}>
                Já está no Financeiro
              </StepButton>
            }
            title="Você já lançou esta taxa?"
            description="Ela sai da lista e nada é lançado. Se o valor mudar na locação, você é avisado aqui. Você pode restaurar em Confirmadas."
            confirmLabel="Já está no Financeiro"
            destructive={false}
            onConfirm={() => answer("already_recorded")}
            headingRef={headingRef}
          />
          <ConfirmDialog
            trigger={
              <StepButton variant="outline" label={`Descartar: ${name}`} pending={pending}>
                Descartar
              </StepButton>
            }
            title="Descartar a taxa?"
            description="Ela não entra no Financeiro. A locação não muda. Você pode restaurar em Descartadas."
            confirmLabel="Descartar taxa"
            onConfirm={() => answer("discarded")}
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
            onConfirm={() => answer("resolved")}
            headingRef={headingRef}
          />
        </>
      );
    case "discarded":
      return restore;
    default:
      return (
        <>
          {entriesLink}
          {/* Worth nothing by now, it would leave every list. */}
          {!entry_on && fee.amount > 0 && restore}
        </>
      );
  }
}
