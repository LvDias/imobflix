"use client";

import { useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import { ErrorState } from "@/components/shared/error-state";
import { formatMoney } from "@/components/shared/money";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import type { EntryGroup } from "../../shared/amounts";
import { useCatalog } from "../../shared/api/use-catalog";
import { BlockSkeleton } from "../../shared/components/finance-block";
import { Folded } from "../../shared/components/folded";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { TextField } from "../../shared/components/text-field";
import { recordGone } from "../../shared/messages";
import { removeTransfer, updateTransfer, useTransfer, type Transfer, type TransferSide } from "../api/transfers";
import { statusFor } from "../options";
import {
  parts,
  sideOf,
  transferFieldNames,
  transferInput,
  transferSchema,
  type Part,
  type PartInput,
  type TransferInput,
  type TransferOutput,
} from "../../shared/schemas/transfer";
import { AmountField, EntryDateField, NoteField, StatusField } from "./common-fields";
import { receiverGroups, senderGroups, SideFields, type TransferFormReturn } from "../../shared/components/side-fields";

type Props = { headingRef: HeadingRef; onClose: () => void };

export function TransferEdit({ id, ...props }: Props & { id: string }) {
  const query = useTransfer(id);
  if (query.data) return <TransferEditForm {...props} loaded={query.data} />;
  if (query.isPending) {
    return (
      <BlockSkeleton>
        <Skeleton className="h-72 w-full" />
      </BlockSkeleton>
    );
  }
  const status = query.error instanceof ApiError ? query.error.status : undefined;
  if (status === 403) return <p className="text-sm">Só quem tem acesso aos dois livros pode alterar.</p>;
  if (status === 404) return <p className="text-sm">{recordGone}</p>;
  return (
    <ErrorState
      description="Não foi possível carregar a transferência."
      retrying={query.isFetching}
      onRetry={() => void query.refetch()}
    />
  );
}

const sidesOf = (transfer: Transfer) =>
  parts.flatMap((part) => {
    const side = transfer[part];
    return side ? [{ part, side }] : [];
  });

type Named = { id: string; name: string };

const fieldsOf = (part: Part) =>
  [`${part}_description`, `${part}_category`, `${part}_subcategory`, `${part}_account`] as const;

const partInput = ({ book, entry }: TransferSide): PartInput => ({
  book: book.id,
  category: entry.category.id,
  subcategory: entry.subcategory?.id ?? "",
  account: entry.account?.id ?? "",
  description: entry.description,
});

function inputOf(transfer: Transfer): TransferInput {
  const sides = sidesOf(transfer);
  const { entry } = transfer.receiver;
  const separate = sides.some(({ side }) => side.entry.description !== entry.description);
  return transferInput(
    {
      amount: formatMoney(entry.amount),
      date: entry.date,
      status: entry.status,
      description: separate ? "" : entry.description,
      separate,
      note: transfer.expense?.entry.note ?? "",
    },
    Object.fromEntries(sides.map(({ part, side }) => [part, partInput(side)])),
  );
}

function namesOf({ sender, receiver, expense }: Transfer): Record<Part, string> {
  return {
    sender: sender?.book.name ?? "",
    receiver: expense ? `${receiver.book.name} (aporte)` : receiver.book.name,
    expense: expense ? `${expense.book.name} (gasto)` : "",
  };
}

function groupsOf(part: Part, isPersonalMoney: boolean): EntryGroup[] {
  if (part === "expense") return ["expense"];
  if (part === "sender") return senderGroups;
  return isPersonalMoney ? ["contribution"] : receiverGroups;
}

function withSides(failure: unknown, names: string[], isSeparate: boolean, hasNote: boolean) {
  if (!(failure instanceof ApiError) || failure.status !== 422 || !failure.detail) return failure;
  const { code, field, message } = failure.detail;
  const places = new Intl.ListFormat("pt-BR").format(names.map((name) => `em ${name}`));
  const text =
    field === "description" && isSeparate
      ? `Confira a descrição ${places}: ${message}`
      : field === "note" && !hasNote
        ? `Confira a observação ${places}: ${message} Para corrigir, abra cada lançamento na lista.`
        : undefined;
  return text ? new ApiError(new Response(null, { status: 422 }), { error: { code, message: text } }) : failure;
}

function TransferEditForm({ loaded, headingRef, onClose }: Props & { loaded: Transfer }) {
  const [transfer] = useState(loaded);
  const form: TransferFormReturn = useForm<TransferInput, unknown, TransferOutput>({
    resolver: zodResolver(transferSchema),
    defaultValues: inputOf(transfer),
  });
  const [date, status, separate] = useWatch({ control: form.control, name: ["date", "status", "separate"] });
  const sides = sidesOf(transfer);
  const names = namesOf(transfer);
  const isPersonalMoney = Boolean(transfer.expense);
  const hasAccount = (part: Part, entry: TransferSide["entry"]) => !entry.card && (!isPersonalMoney || part === "sender");
  const { entry: main } = transfer.receiver;
  const differs = sides.some(({ side: { entry } }) => entry.date !== main.date || (!entry.card && entry.status !== main.status));

  const save = async (values: TransferOutput) => {
    const changed = (part: Part) => {
      const side = transfer[part];
      return (
        side && {
          ...sideOf(values, part),
          description: separate ? values[`${part}_description`] : values.description,
          note: part === "expense" ? values.note : (side.entry.note ?? null),
        }
      );
    };
    const { amount, date, status } = values;
    const receiver = changed("receiver");
    if (!receiver) throw new Error("transfer without receiver");
    try {
      return await updateTransfer(transfer.id, {
        version: transfer.version,
        amount,
        date,
        status,
        receiver,
        sender: changed("sender") ?? null,
        expense: changed("expense") ?? null,
      });
    } catch (failure) {
      throw withSides(
        failure,
        sides.map(({ part }) => names[part]),
        separate,
        isPersonalMoney,
      );
    }
  };

  return (
    <RecordForm
      form={form}
      recordId={transfer.id}
      onSave={save}
      done={isPersonalMoney ? "Gasto e aporte salvos." : "Transferência salva."}
      fieldNames={transferFieldNames}
      removal={{ ...removalTexts(transfer), run: () => removeTransfer(transfer) }}
      headingRef={headingRef}
      onClose={onClose}
    >
      <Books transfer={transfer} />
      {differs && (
        <p className="text-sm">
          Os lados têm data ou situação diferentes. Ao salvar, todos ficam com a data e a situação daqui.
        </p>
      )}
      <AmountField form={form} />
      <EntryDateField control={form.control} />
      {!separate && <TextField form={form} name="description" label="Descrição" />}
      <StatusField
        value={statusFor({ status, date, source: "" })}
        onChange={(next) => form.setValue("status", next, { shouldDirty: true })}
        error={form.formState.errors.status?.message}
      />
      {sides.map(({ part, side: { book, entry } }) => (
        <div key={part} className="space-y-3">
          <Folded
            form={form}
            names={fieldsOf(part)}
            label={() => (
              <span className="min-w-0 flex-1 wrap-anywhere">
                <span className="block font-semibold">Em {names[part]}</span>{" "}
                <FilledSide form={form} part={part} side={{ book, entry }} hasAccount={hasAccount(part, entry)} />
              </span>
            )}
          >
            {separate && (
              <TextField form={form} name={`${part}_description`} label={`Descrição em ${names[part]}`} />
            )}
            <SideFields
              form={form}
              part={part}
              bookId={book.id}
              groups={groupsOf(part, isPersonalMoney)}
              categoryLabel={`Categoria em ${names[part]}`}
              accountLabel={hasAccount(part, entry) ? `Conta bancária em ${names[part]} (opcional)` : undefined}
              withSubcategory
              current={entry}
            />
          </Folded>
          {entry.card && (
            <p className="text-sm">
              Pago com o cartão {entry.card.name}. Fica aguardando até você registrar o pagamento da fatura.
            </p>
          )}
        </div>
      ))}
      {isPersonalMoney && <NoteField form={form} />}
    </RecordForm>
  );
}

// What the closed row of a side holds, before the categories arrive too.
function FilledSide({
  form,
  part,
  side: { book, entry },
  hasAccount,
}: {
  form: TransferFormReturn;
  part: Part;
  side: TransferSide;
  hasAccount: boolean;
}) {
  const { data: catalog } = useCatalog(book.id);
  const [description, category, subcategory, account] = useWatch({ control: form.control, name: fieldsOf(part) });
  const separate = useWatch({ control: form.control, name: "separate" });
  const nameIn = (records: Named[] | undefined, chosen: string, current: Named | null | undefined) =>
    records?.find(({ id }) => id === chosen)?.name ?? (current?.id === chosen ? current.name : undefined);
  return (
    <span className="block text-muted-foreground">
      {[
        separate && description,
        nameIn(catalog?.categories, category, entry.category) ?? "Sem categoria",
        nameIn(catalog?.subcategories, subcategory, entry.subcategory),
        hasAccount && (nameIn(catalog?.accounts, account, entry.account) ?? "Sem conta"),
      ]
        .filter(Boolean)
        .join(" · ")}
    </span>
  );
}

function Books({ transfer: { sender, receiver, expense } }: { transfer: Transfer }) {
  if (expense) {
    return (
      <p className="text-sm">
        Gasto e aporte em {receiver.book.name}
        {sender ? `, com dinheiro de ${sender.book.name}.` : ". O livro pessoal ainda não foi informado."}
      </p>
    );
  }
  return (
    <p className="text-sm">
      De {sender?.book.name} para {receiver.book.name}.
    </p>
  );
}

function removalTexts({ sender, expense }: Transfer) {
  if (!expense) {
    return {
      label: "Excluir transferência",
      title: "Excluir a transferência?",
      description: "Os dois lados serão excluídos.",
      confirmLabel: "Excluir transferência",
      done: "Transferência excluída.",
    };
  }
  return {
    label: "Excluir gasto e aporte",
    title: "Excluir o gasto e o aporte?",
    description: sender
      ? `O gasto, o aporte e o lançamento em ${sender.book.name} serão excluídos.`
      : "O gasto e o aporte serão excluídos.",
    confirmLabel: "Excluir tudo",
    done: "Gasto e aporte excluídos.",
  };
}
