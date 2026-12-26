import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { dropDoubt, leavesWithAccess } from "@/components/shared/lasting-notice";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatMoney } from "@/components/shared/money";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { focusHeadingIfLost, type HeadingRef } from "../../shared/components/record-sheet";
import { sayActionFailure } from "../../shared/action-doubt";
import { undoPayment, type InvoicePayment } from "../api/invoices";
import { actionFailure } from "../../shared/invoice-texts";
import { shownDate } from "../../shared/periods";

const undoText = (count: number) =>
  count === 1
    ? "O lançamento deste pagamento volta para Aguardando e a fatura fica pendente de novo."
    : `Os ${count} lançamentos deste pagamento voltam para Aguardando e a fatura fica pendente de novo.`;

export function Payments({
  bookId,
  cardId,
  invoiceText,
  payments,
  isPaid,
  headingRef,
}: {
  bookId: string;
  cardId: string;
  // Which one, for who is on another page.
  invoiceText: string;
  payments: InvoicePayment[];
  isPaid: boolean;
  headingRef: HeadingRef;
}) {
  const client = useQueryClient();
  const reload = () => client.invalidateQueries({ queryKey: ["finance"] });
  const undo = useMutation({
    mutationFn: (paymentId: string) => undoPayment(bookId, cardId, paymentId),
    onSuccess: async (_, id) => {
      dropDoubt(id);
      await reload();
      toast.success("Pagamento desfeito.");
      focusHeadingIfLost(headingRef);
    },
    onError: async (error, id) => {
      const what = `o pagamento da ${invoiceText} foi desfeito`;
      leavesWithAccess(sayActionFailure(id, error, actionFailure(error), what, "confira na fatura antes de repetir"));
      await reload();
      focusHeadingIfLost(headingRef);
    },
  });

  if (payments.length === 0) return null;
  const only = isPaid && payments.length === 1;
  return (
    <ul className="space-y-3">
      {payments.map(({ id, date, account, total, entry_count }) => {
        const undoing = undo.isPending && undo.variables === id;
        const which = `R$ ${formatMoney(total)} em ${shownDate(date)}`;
        return (
          <li key={id} className="flex flex-col gap-2 md:flex-row md:items-center md:justify-between">
            <p className="text-sm wrap-anywhere">
              {only ? (
                "Paga"
              ) : (
                <>
                  <Money cents={total} /> pagos
                </>
              )}{" "}
              em {shownDate(date)} pela conta {account.name}.
            </p>
            <ConfirmDialog
              trigger={
                <Button
                  variant="link"
                  className="h-11 justify-start px-0 underline md:h-9"
                  aria-disabled={undo.isPending}
                  aria-label={only || undoing ? undefined : `Desfazer pagamento de ${which}`}
                >
                  {undoing ? "Aguarde…" : "Desfazer pagamento"}
                </Button>
              }
              title="Desfazer o pagamento?"
              description={only ? undoText(entry_count) : `Pagamento de ${which}. ${undoText(entry_count)}`}
              confirmLabel="Desfazer pagamento"
              onConfirm={() => {
                if (!undo.isPending) undo.mutate(id);
              }}
              headingRef={headingRef}
            />
          </li>
        );
      })}
    </ul>
  );
}
