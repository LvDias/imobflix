"use client";

import { useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useFormState, useWatch } from "react-hook-form";
import { LeaveDialog } from "@/components/shared/leave-dialog";
import { StatusBadge } from "@/components/shared/status-badge";
import { entryGroups } from "../../shared/amounts";
import { useEntryInvoice, type Entry } from "../../shared/api/entry-invoice";
import type { Book } from "../../shared/api/use-books";
import type { Catalog } from "../../shared/api/use-catalog";
import { EntryAmount } from "../../shared/components/entry-amount";
import { ExternalReference } from "../../shared/components/external-reference";
import { Fact, Facts } from "../../shared/components/facts";
import { InvoiceOfEntry } from "../../shared/components/invoice-of-entry";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { entryStatuses } from "../../shared/statuses";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { shownDate } from "../../shared/periods";
import { fieldsOf, updateEntry } from "../api/entries";
import { isPersonalMoney, methods, subcategoriesOf, withCurrent } from "../options";
import { linkedEntrySchema } from "../schemas/entry";
import { NoteField } from "./common-fields";

type Props = {
  book: Book;
  entry: Entry;
  catalog: Catalog;
  headingRef: HeadingRef;
  onClose: () => void;
  onOpenTransfer: (id: string) => void;
};

export function LinkedEntry(props: Props) {
  const { entry } = props;
  if (!entry.has_hidden_side) return <LinkedForm {...props} />;
  return (
    <>
      <EntryFacts entry={entry}>
        <Fact label="Categoria">{[entry.category.name, entry.subcategory?.name].filter(Boolean).join(" · ")}</Fact>
      </EntryFacts>
      <p className="text-sm">Só quem tem acesso aos dois livros pode alterar.</p>
    </>
  );
}

function EntryFacts({ entry, children }: { entry: Entry; children?: React.ReactNode }) {
  const source = entry.card ?? entry.account;
  return (
    <Facts>
      {!entry.has_hidden_side && <Fact label="Descrição">{entry.description}</Fact>}
      <Fact label={entryGroups[entry.group].label}>
        <EntryAmount entry={entry} />
      </Fact>
      <Fact label="Data">{shownDate(entry.date)}</Fact>
      <Fact label="Situação">
        <StatusBadge status={entryStatuses[entry.status]} />
      </Fact>
      {!entry.has_hidden_side && (
        <>
          <Fact label="Conta ou cartão">{source?.name ?? "Sem conta"}</Fact>
          <Fact label="Forma">{methods.find(({ value }) => value === entry.payment_method)?.label}</Fact>
        </>
      )}
      {children}
    </Facts>
  );
}

function LinkedForm({ book, entry, catalog, headingRef, onClose, onOpenTransfer }: Props) {
  const form = useForm({
    resolver: zodResolver(linkedEntrySchema),
    defaultValues: {
      category: entry.category.id,
      subcategory: entry.subcategory?.id ?? "",
      note: entry.note ?? "",
    },
  });
  const { isDirty } = useFormState({ control: form.control });
  const category = useWatch({ control: form.control, name: "category" });
  const categories = withCurrent(
    catalog.categories.filter(({ group }) => group === entry.group),
    entry.category,
  );
  const subcategories = withCurrent(
    subcategoriesOf(catalog, category),
    category === entry.category.id ? entry.subcategory : undefined,
  );

  return (
    <RecordForm
      form={form}
      recordId={entry.id}
      onSave={({ category, subcategory, note }) =>
        updateEntry(book.id, entry, {
          ...fieldsOf(entry),
          category,
          subcategory: subcategory || null,
          note: note || null,
        })
      }
      done="Lançamento salvo."
      headingRef={headingRef}
      onClose={onClose}
    >
      <OriginNote
        bookId={book.id}
        entry={entry}
        catalog={catalog}
        unsaved={isDirty}
        headingRef={headingRef}
        onOpenTransfer={onOpenTransfer}
      />
      <EntryFacts entry={entry} />
      <SelectField
        form={form}
        name="category"
        label="Categoria"
        onChange={(chosen) => {
          const fits = subcategoriesOf(catalog, chosen).some(({ id }) => id === form.getValues("subcategory"));
          if (!fits) form.setValue("subcategory", "", { shouldDirty: true });
        }}
        options={optionsOf(categories)}
        emptyLabel="Escolha uma categoria"
      />
      {subcategories.length > 0 && (
        <SelectField
          form={form}
          name="subcategory"
          label="Subcategoria (opcional)"
          options={optionsOf(subcategories)}
          emptyLabel="Nenhuma"
        />
      )}
      <NoteField form={form} />
      {entry.card && !entry.invoice_payment_id && (
        <InvoiceOfEntry bookId={book.id} entry={entry} headingRef={headingRef} onMoved={onClose} unsaved={isDirty} folded />
      )}
      <ExternalReference text={entry.external_reference} />
    </RecordForm>
  );
}

type Origin = { text: string; action?: string; path?: string; params?: Record<string, string>; after?: string };

function originOf(entry: Entry, hasInvoice: boolean): Origin | undefined {
  const { origin, transfer_id, invoice_payment_id, card } = entry;
  if (invoice_payment_id && card) {
    if (!hasInvoice) {
      return { text: "O cartão desta compra foi excluído e a fatura está paga. Valor, data e situação não mudam mais." };
    }
    return {
      text: "Esta fatura está paga. Para desfazer o pagamento e alterar,",
      action: "abra a fatura",
      path: "/financeiro/cartoes",
      params: { cartao: card.id },
    };
  }
  const change = "Para mudar valor, data ou situação,";
  if (origin === "charge") {
    return { text: `Criado por uma cobrança. ${change}`, action: "abra a cobrança", path: "/financeiro/avisos" };
  }
  if (origin === "loan") {
    return {
      text: `Criado por uma parcela de empréstimo. ${change}`,
      action: "abra o empréstimo",
      path: "/financeiro/dividas",
    };
  }
  if (origin === "commission_share" && !transfer_id) {
    const commission = { action: "abra a comissão", path: "/financeiro/comissoes" };
    // Only a reopened deal cancels it, and then its commission is in Encerradas.
    if (entry.status === "cancelled") {
      return {
        ...commission,
        text: "Este repasse foi cancelado porque o negócio foi reaberto. Para tirar o parceiro,",
        params: { ver: "encerradas" },
      };
    }
    return {
      ...commission,
      text: `É a parte do parceiro numa comissão. ${change}`,
      params: { ver: "confirmadas" },
      after: "Se ela não estiver em Confirmadas, procure em Pendências.",
    };
  }
  if (!transfer_id) return undefined;
  if (isPersonalMoney(entry)) {
    return { text: `Criado por um gasto pago com dinheiro pessoal. ${change}`, action: "abra o gasto" };
  }
  const start = origin === "transfer" ? "Criado por uma" : "Faz parte de uma";
  return { text: `${start} transferência entre livros. ${change}`, action: "abra a transferência" };
}

function OriginNote({
  bookId,
  entry,
  catalog,
  unsaved,
  headingRef,
  onOpenTransfer,
}: {
  bookId: string;
  entry: Entry;
  catalog: Catalog;
  unsaved: boolean;
  headingRef: HeadingRef;
  onOpenTransfer: (id: string) => void;
}) {
  const [asking, setAsking] = useState(false);
  const router = useRouter();
  const { href } = useFinanceAddress();
  // The catalog has only the cards in use: the invoices of a removed card cannot be opened.
  const hasInvoice = Boolean(entry.invoice_payment_id) && catalog.cards.some(({ id }) => id === entry.card?.id);
  const { data: invoice } = useEntryInvoice(bookId, entry.id, hasInvoice);
  const origin = originOf(entry, hasInvoice);
  const address =
    origin?.path && href(origin.path, { ...origin.params, ...(invoice && { fatura: invoice.current.closing_on }) });
  const leave = () => {
    if (address) router.push(address);
    else if (entry.transfer_id) onOpenTransfer(entry.transfer_id);
  };

  if (!origin) return null;
  if (!origin.action) return <p className="text-sm">{origin.text}</p>;
  return (
    <>
      <p className="text-sm">
        {origin.text}{" "}
        {address ? (
          <Link
            href={address}
            className="rounded-sm text-primary underline"
            onClick={(event) => {
              if (!unsaved) return;
              event.preventDefault();
              setAsking(true);
            }}
          >
            {origin.action}
          </Link>
        ) : (
          <button
            type="button"
            className="rounded-sm text-primary underline"
            onClick={() => (unsaved ? setAsking(true) : leave())}
          >
            {origin.action}
          </button>
        )}
        .{origin.after && ` ${origin.after}`}
      </p>
      <LeaveDialog
        open={asking}
        onStay={() => setAsking(false)}
        onLeave={() => {
          setAsking(false);
          leave();
        }}
        fallbackFocus={headingRef}
        title="Descartar o que você digitou?"
        description="O que você digitou será perdido."
        leaveLabel="Descartar"
      />
    </>
  );
}
