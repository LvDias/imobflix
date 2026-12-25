import { focusNext } from "@/components/shared/focus-next";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { formatMoney } from "@/components/shared/money";
import type { HeadingRef } from "../../shared/components/record-sheet";

export type Difference = { sum: number; amount: number };

export function DifferenceDialog({
  difference,
  onClose,
  onConfirm,
  partsRef,
}: {
  difference?: Difference;
  onClose: () => void;
  onConfirm: () => void;
  partsRef: HeadingRef;
}) {
  return (
    <AlertDialog open={difference !== undefined} onOpenChange={(open) => !open && onClose()}>
      {difference && (
        <AlertDialogContent
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            focusNext(null, partsRef.current);
          }}
        >
          <AlertDialogHeader>
            <AlertDialogTitle>Confirmar com diferença?</AlertDialogTitle>
            <AlertDialogDescription>
              As parcelas somam R$&nbsp;{formatMoney(difference.sum)} e a comissão é de R$&nbsp;
              {formatMoney(difference.amount)}. Só as parcelas entram no financeiro.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel className="h-11 md:h-9">Rever parcelas</AlertDialogCancel>
            <AlertDialogAction className="h-11 md:h-9" onClick={onConfirm}>
              Confirmar assim
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      )}
    </AlertDialog>
  );
}
