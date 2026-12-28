"use client";

import { useEffect, useEffectEvent, useRef } from "react";
import { CircleAlert } from "lucide-react";
import Link from "next/link";
import { businessDate } from "@/components/shared/business-date";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatMoney } from "@/components/shared/money";
import { Button } from "@/components/ui/button";
import { useCurrentUser } from "@/lib/session";
import { ExternalReference } from "../../shared/components/external-reference";
import { isConflict, isStale, WriteFailure } from "../../shared/components/record-form";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { useRecordAction } from "../../shared/components/use-record-action";
import { endCharge, setChargeActive, undoPayment, type Charge } from "../api/charges";
import { shownDate } from "../../shared/periods";
import { isWaiting, lateText, paidUntilText } from "./charge-facts";
import { LastPayments } from "./last-payments";

type ChargeAction = { name: string; run: () => Promise<unknown>; done: string; onCard?: boolean };

const wideButton = "h-11 w-full";

function endingText({ late_total, waiting = [] }: Charge) {
  const late = late_total > 0 ? ` Há R$ ${formatMoney(late_total)} em atraso, que ficam só no histórico.` : "";
  const leaving =
    waiting.length > 1
      ? ` ${waiting.length} gastos desta cobrança que estão em Aguardando saem do livro.`
      : waiting.length === 1
        ? " 1 gasto desta cobrança que está em Aguardando sai do livro."
        : "";
  return `Ela para de somar hoje e sai dos totais.${late}${leaving} Não dá para reabrir. Os pagamentos já registrados continuam.`;
}

export function SavedCharge({
  charge,
  unsaved = false,
  outdatedId,
  onOutdated,
  onPay,
  onClose,
  children,
}: {
  charge: Charge;
  // The form has changes that are not saved: nothing else is done until they are.
  unsaved?: boolean;
  // Of the text that says that the form cannot be saved any more, and when that happens.
  outdatedId?: string;
  onOutdated?: () => void;
  onPay?: () => void;
  onClose: () => void;
  children?: React.ReactNode;
}) {
  const { element, act, error, unconfirmed, last, pending, reloading, isOutdated } = useRecordAction<ChargeAction>(
    onClose,
    "Cobranças",
    unsaved,
  );
  const held = unsaved || isOutdated;
  const tellOutdated = useEffectEvent(() => onOutdated?.());
  useEffect(() => {
    if (isOutdated) tellOutdated();
  }, [isOutdated]);
  const inInvoice = error && isConflict(error) && !isStale(error) && last?.onCard;
  const { href } = useFinanceAddress();
  const headingRef = useRef<HTMLDivElement>(null);
  const ended = charge.status === "ended";
  const { data: user } = useCurrentUser();
  const willEnter =
    user?.auto_charges_enabled && charge.enters_on_due && charge.is_active && (charge.next_due_date ?? "") > businessDate();
  return (
    <div ref={element} className={ended ? "space-y-6 border-t pt-6" : "space-y-6"}>
      <div ref={headingRef} tabIndex={-1} className="space-y-2 empty:hidden">
        {error && <WriteFailure error={error} unconfirmed={unconfirmed} reloading={reloading} />}
        {inInvoice && (
          <Link
            href={href("/financeiro/cartoes", { livro: charge.book_id, cartao: charge.card?.id ?? null })}
            className="inline-flex min-h-11 items-center text-sm text-primary underline underline-offset-4"
          >
            Ver as faturas
          </Link>
        )}
      </div>
      {!ended && (
        <div className="space-y-1 text-sm">
          <p className="font-semibold">Próximo vencimento: {shownDate(charge.next_due_date ?? "")}</p>
          {charge.late_count > 0 && (
            <p className="flex items-center gap-1.5 font-semibold">
              <CircleAlert className="size-4 shrink-0 text-destructive" aria-hidden />
              {lateText(charge)}
            </p>
          )}
          <p>{paidUntilText(charge)}</p>
          {isWaiting(charge) ? (
            <p>O gasto deste vencimento já está em Lançamentos, como Aguardando.</p>
          ) : (
            willEnter && <p>No dia do vencimento, o gasto entra sozinho em Lançamentos.</p>
          )}
        </div>
      )}
      <LastPayments
        charge={charge}
        foldsOlder={!ended}
        undo={(payment) =>
          !held && (
          <ConfirmDialog
            trigger={
              <Button type="button" variant="outline" className={wideButton} aria-disabled={pending}>
                Desfazer último pagamento
              </Button>
            }
            title="Desfazer o último pagamento?"
            description={`O gasto de R$ ${formatMoney(payment.amount)} será excluído e a cobrança volta ao vencimento de ${shownDate(payment.due_date)}.`}
            confirmLabel="Desfazer pagamento"
            onConfirm={() =>
              void act({
                name: "Desfazer pagamento",
                run: () => undoPayment(charge, payment.id),
                done: "Pagamento desfeito.",
                onCard: Boolean(charge.card) && payment.entry_status === "settled",
              })
            }
            headingRef={headingRef}
          />
        )}
      />
      {held && (
        <p id={outdatedId} className="text-sm text-muted-foreground">
          {isOutdated
            ? "A cobrança mudou, e o que você digitou não pode mais ser salvo aqui. Copie o que precisar, feche e confira em Cobranças."
            : "Salve ou cancele as mudanças para registrar ou desfazer pagamentos, desativar ou encerrar."}
        </p>
      )}
      {!held && onPay && (
        <Button type="button" variant="outline" className={wideButton} onClick={onPay}>
          Registrar pagamento
        </Button>
      )}
      {children}
      {!ended && !held && (
        <div className="space-y-2 border-t pt-6">
          {charge.is_active ? (
            <ConfirmDialog
              trigger={
                <Button type="button" variant="outline" className={wideButton} aria-disabled={pending}>
                  Desativar
                </Button>
              }
              title="Desativar a cobrança?"
              description="Você para de receber avisos, mas o atraso continua somando, em um total separado. Se ela acabou, use Encerrar."
              confirmLabel="Desativar cobrança"
              onConfirm={() => void act({ name: "Desativar", run: () => setChargeActive(charge, false), done: "Cobrança desativada." })}
              headingRef={headingRef}
            />
          ) : (
            <Button
              type="button"
              variant="outline"
              className={wideButton}
              aria-disabled={pending}
              onClick={() => void act({ name: "Reativar", run: () => setChargeActive(charge, true), done: "Cobrança reativada." })}
            >
              Reativar
            </Button>
          )}
          <ConfirmDialog
            trigger={
              <Button type="button" variant="destructive" className={wideButton} aria-disabled={pending}>
                Encerrar
              </Button>
            }
            title="Encerrar a cobrança?"
            description={endingText(charge)}
            confirmLabel="Encerrar cobrança"
            onConfirm={() => void act({ name: "Encerrar", run: () => endCharge(charge), done: "Cobrança encerrada." })}
            headingRef={headingRef}
          />
        </div>
      )}
      <ExternalReference text={charge.external_reference} />
    </div>
  );
}
