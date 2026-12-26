"use client";

import { useRef, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Controller, useForm } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { FormSheet } from "@/components/shared/form-sheet";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import type { Book } from "../../shared/api/use-books";
import { useCatalog, type Account } from "../../shared/api/use-catalog";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import { focusHeadingIfLost, type HeadingRef } from "../../shared/components/record-sheet";
import { useActionId } from "../../shared/components/use-action-id";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { isRefusal } from "../../shared/invoice-texts";
import { invoiceQuery, payInvoice, type Invoice, type InvoiceSummary } from "../api/invoices";
import { paymentSchema } from "../schemas/payment";

type Props = { book: Book; invoice: Invoice; headingRef: HeadingRef };

export function PaymentSheet({ book, invoice, headingRef }: Props) {
  const [open, setOpen] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const { status } = invoice.summary;
  return (
    <>
      {(status === "closed" || status === "late") && (
        <Button ref={buttonRef} className="h-11 md:h-9 md:self-start" onClick={() => setOpen(true)}>
          Registrar pagamento
        </Button>
      )}
      <FormSheet
        title="Registrar pagamento da fatura"
        description={`Livro: ${bookLabel(book)}`}
        open={open}
        onOpenChange={setOpen}
        onCloseAutoFocus={() => {
          buttonRef.current?.focus();
          focusHeadingIfLost(headingRef);
        }}
      >
        <PaymentContent book={book} invoice={invoice} headingRef={headingRef} onClose={() => setOpen(false)} />
      </FormSheet>
    </>
  );
}

function PaymentContent({ book, ...props }: Props & { onClose: () => void }) {
  const { href } = useFinanceAddress();
  return (
    <FinanceBlock
      query={useCatalog(book.id)}
      errorText="Não foi possível carregar as contas bancárias."
      skeleton={<Skeleton className="h-60 w-full" />}
    >
      {({ accounts }) =>
        accounts.length === 0 ? (
          <p className="text-sm">
            Cadastre uma conta bancária para registrar o pagamento.{" "}
            <Link href={href("/financeiro/ajustes", { secao: "contas" })} className="text-primary underline">
              Ir para contas bancárias
            </Link>
          </p>
        ) : (
          <PaymentForm book={book} accounts={accounts} {...props} />
        )
      }
    </FinanceBlock>
  );
}

function PaymentForm({
  book,
  invoice: { card, summary },
  accounts,
  headingRef,
  onClose,
}: Props & { accounts: Account[]; onClose: () => void }) {
  const client = useQueryClient();
  const router = useRouter();
  const { href } = useFinanceAddress();
  const actionId = useActionId();
  const [seen, setSeen] = useState(summary);
  const form = useForm({
    resolver: zodResolver(paymentSchema),
    defaultValues: { account: accounts.length === 1 ? accounts[0].id : "", date: businessDate() },
  });
  const { errors } = form.formState;

  const pay = async (values: { account: string; date: string }) => {
    const content = { ...values, total: seen.pending };
    try {
      return await payInvoice(book.id, card.id, seen.closing_on, { ...content, action_id: actionId(content) });
    } catch (failure) {
      if (isRefusal(failure)) {
        const fresh = await client
          .fetchQuery(invoiceQuery(book.id, card.id, seen.closing_on))
          .catch(() => undefined);
        if (fresh?.summary.pending) setSeen(fresh.summary);
      }
      throw failure;
    }
  };

  return (
    <RecordForm
      form={form}
      onSave={pay}
      done={`Fatura paga. ${seen.pending_count === 1 ? "1 lançamento efetivado" : `${seen.pending_count} lançamentos efetivados`}.`}
      doneAction={() => ({ label: "Paguei menos", onClick: () => router.push(href("/financeiro/dividas")) })}
      saveLabel="Registrar pagamento"
      headingRef={headingRef}
      onClose={onClose}
    >
      <AmountToPay invoice={seen} />
      <FormField label="Conta bancária" error={errors.account?.message}>
        {(control) => (
          <NativeSelect {...control} {...form.register("account")}>
            <NativeSelectOption value="">Escolha uma conta</NativeSelectOption>
            {accounts.map(({ id, name }) => (
              <NativeSelectOption key={id} value={id}>
                {name}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      <Controller
        control={form.control}
        name="date"
        render={({ field }) => (
          <DateField {...field} label="Data do pagamento" max={businessDate()} error={errors.date?.message} />
        )}
      />
      <div className="space-y-2 text-sm">
        <p>{settledText(seen)}</p>
        <p>
          Se este pagamento já entrou pela importação do extrato, mude antes o lançamento importado para Cancelado, em
          Lançamentos, para não contar duas vezes.
        </p>
      </div>
    </RecordForm>
  );
}

function AmountToPay({ invoice: { pending, total, settled } }: { invoice: InvoiceSummary }) {
  return (
    <div className="space-y-1">
      <p className="text-sm font-semibold">{settled > 0 ? "Falta pagar" : "Total da fatura"}</p>
      <p className="text-xl font-semibold">
        <Money cents={pending} />
      </p>
      {settled > 0 && (
        <p className="text-sm">
          De um total de <Money cents={total} />. O restante já foi pago.
        </p>
      )}
      <p className="text-sm text-muted-foreground">
        O pagamento é sempre {settled > 0 ? "de tudo o que falta" : "do valor total"}. Pagou menos? Registre assim mesmo e,
        depois, cadastre em Dívidas o que faltou pagar.
      </p>
    </div>
  );
}

function settledText({ pending_count: count, settled }: InvoiceSummary) {
  const one = count === 1;
  if (settled > 0) {
    return one
      ? "O 1 lançamento que falta passa para Efetivado. Nenhum gasto novo é criado."
      : `Os ${count} lançamentos que faltam passam para Efetivado. Nenhum gasto novo é criado.`;
  }
  return one
    ? "O lançamento desta fatura passa para Efetivado. Nenhum gasto novo é criado, porque ele já está nos seus gastos."
    : `Os ${count} lançamentos desta fatura passam para Efetivado. Nenhum gasto novo é criado, porque eles já estão nos seus gastos.`;
}
