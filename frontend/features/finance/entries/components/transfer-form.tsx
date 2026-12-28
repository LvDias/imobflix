"use client";

import Link from "next/link";
import { useEffect, useEffectEvent } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { ArrowUpDown } from "lucide-react";
import { useForm, useWatch } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { useFormSteps } from "@/components/shared/form-steps";
import { formatMoney, parseMoney } from "@/components/shared/money";
import { Button } from "@/components/ui/button";
import { useCurrentUser } from "@/lib/session";
import { entryGroups } from "../../shared/amounts";
import { useBooks, type Book } from "../../shared/api/use-books";
import { useCatalog } from "../../shared/api/use-catalog";
import { bookLabel } from "../../shared/components/book-picker";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { SelectField } from "../../shared/components/select-field";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { registerTransfer } from "../api/transfers";
import { statusFor } from "../options";
import {
  sideOf,
  transferFieldNames,
  transferInput,
  transferSchema,
  type TransferInput,
  type TransferOutput,
} from "../../shared/schemas/transfer";
import { suggestedCategories, suggestedDescription } from "../../shared/suggestions";
import { AmountField, EntryDateField, StatusField } from "./common-fields";
import {
  receiverGroups,
  senderGroups,
  SideFields,
  useCategoriesArriving,
  type TransferFormReturn,
} from "../../shared/components/side-fields";
import { Choices } from "../../shared/components/choices";

export type TransferDraft = Pick<TransferInput, "amount" | "date" | "description"> & {
  direction: "contribution" | "withdrawal";
};

const fieldsOfSteps = [
  ["sender_book", "receiver_book", "amount", "date", "status"],
  ["description", "sender_category", "sender_account", "receiver_category", "receiver_account"],
] as const;

type Props = { book: Book; draft?: TransferDraft; headingRef: HeadingRef; onClose: () => void };

export function TransferForm(props: Props) {
  const { data: user } = useCurrentUser();
  const { data: books = [] } = useBooks();
  const others = books.filter(({ id }) => id !== props.book.id);
  const other = others.find(({ kind }) => kind !== props.book.kind) ?? others[0];
  if (!other) {
    return (
      <div className="space-y-4">
        <p className="text-sm">Para transferir, você precisa ter acesso a dois livros.</p>
        {user?.workspace?.permissions.includes("finance:manage") ? (
          <Button asChild className="h-11 md:h-9">
            <Link href="/financeiro/ajustes?secao=livros&novo=1">Criar livro</Link>
          </Button>
        ) : (
          <p className="text-sm">Peça ao titular da conta.</p>
        )}
      </div>
    );
  }
  return <TransferFields {...props} books={books} other={other} />;
}

function TransferFields({ book, books, other, draft, headingRef, onClose }: Props & { books: Book[]; other: Book }) {
  const actionId = useActionId();
  const [from, to] = draft?.direction === "contribution" ? [other, book] : [book, other];
  const form: TransferFormReturn = useForm<TransferInput, unknown, TransferOutput>({
    resolver: zodResolver(transferSchema),
    defaultValues: transferInput(
      {
        amount: "",
        date: businessDate(),
        status: "",
        description: suggestedDescription(from, to),
      },
      { sender: { book: from.id }, receiver: { book: to.id } },
    ),
  });
  const steps = useFormSteps(form, fieldsOfSteps);
  const [senderId, receiverId, date, status] = useWatch({
    control: form.control,
    name: ["sender_book", "receiver_book", "date", "status"],
  });
  const bookOf = (id: string) => books.find((option) => option.id === id) ?? book;
  const [sender, receiver] = [bookOf(senderId), bookOf(receiverId)];
  const suggested = suggestedCategories(sender, receiver);
  const arriving = useCategoriesArriving({ sender: sender.id, receiver: receiver.id });

  const fillDraft = useEffectEvent(() => {
    if (!draft) return;
    form.setValue("amount", draft.amount, { shouldDirty: true });
    form.setValue("date", draft.date, { shouldDirty: true });
    if (draft.description) form.setValue("description", draft.description, { shouldDirty: true });
    form.setFocus("amount");
  });
  useEffect(() => fillDraft(), []);

  const changeBooks = (nextSender: string, nextReceiver: string) => {
    if (form.getValues("description") === suggestedDescription(sender, receiver)) {
      form.setValue("description", suggestedDescription(bookOf(nextSender), bookOf(nextReceiver)));
    }
    const accounts = { [senderId]: form.getValues("sender_account"), [receiverId]: form.getValues("receiver_account") };
    form.setValue("sender_book", nextSender, { shouldDirty: true });
    form.setValue("receiver_book", nextReceiver, { shouldDirty: true });
    form.setValue("sender_category", "");
    form.setValue("receiver_category", "");
    form.setValue("sender_account", accounts[nextSender] ?? "");
    form.setValue("receiver_account", accounts[nextReceiver] ?? "");
    form.clearErrors(["receiver_book", "sender_category", "receiver_category"]);
  };
  const bookOptions = books.map((option) => ({ value: option.id, label: bookLabel(option) }));
  const pair = `${senderId} ${receiverId}`;
  const isProLabore = sender.kind === "business" && receiver.kind === "personal";

  const where = (
    <>
      <div className="space-y-3">
        <SelectField form={form} name="sender_book" label="De" onChange={(id) => changeBooks(id, receiverId)}>
          <Choices options={bookOptions} />
        </SelectField>
        <Button
          type="button"
          variant="outline"
          className="h-11 md:h-9"
          onClick={() => changeBooks(receiverId, senderId)}
        >
          <ArrowUpDown aria-hidden />
          Inverter
        </Button>
        <SelectField form={form} name="receiver_book" label="Para" onChange={(id) => changeBooks(senderId, id)}>
          <Choices options={bookOptions} />
        </SelectField>
      </div>
      <AmountField form={form} />
      <EntryDateField control={form.control} />
      <StatusField
        value={statusFor({ status, date, source: "" })}
        onChange={(next) => form.setValue("status", next, { shouldDirty: true })}
        error={form.formState.errors.status?.message}
      />
    </>
  );
  const details = (
    <>
      <TextField form={form} name="description" label="Descrição" />
      <SideFields
        key={`sender ${pair}`}
        form={form}
        part="sender"
        bookId={sender.id}
        groups={senderGroups}
        categoryLabel={`Categoria em ${sender.name}`}
        categoryHelp={isProLabore ? "É pró-labore? Escolha Pessoas aqui e Trabalho no livro pessoal." : undefined}
        accountLabel={`Conta bancária em ${sender.name} (opcional)`}
        suggestion={suggested.sender}
      />
      <SideFields
        key={`receiver ${pair}`}
        form={form}
        part="receiver"
        bookId={receiver.id}
        groups={receiverGroups}
        categoryLabel={`Categoria em ${receiver.name}`}
        accountLabel={`Conta bancária em ${receiver.name} (opcional)`}
        suggestion={suggested.receiver}
      />
      <Summary form={form} sender={sender} receiver={receiver} />
    </>
  );

  return (
    <RecordForm
      form={form}
      onSave={(values) => {
        const { amount, date, description, status } = values;
        const content = {
          amount,
          date,
          description,
          status,
          sender: { book: values.sender_book, ...sideOf(values, "sender") },
          receiver: { book: values.receiver_book, ...sideOf(values, "receiver") },
        };
        return registerTransfer({ ...content, action_id: actionId(content) });
      }}
      done="Transferência registrada."
      fieldNames={transferFieldNames}
      arriving={arriving}
      headingRef={headingRef}
      onClose={onClose}
      steps={{
        control: steps,
        items: [
          { title: "De onde para onde", content: where },
          { title: "Descrição e categorias", content: details },
        ],
      }}
    />
  );
}

function Summary({ form, sender, receiver }: { form: TransferFormReturn; sender: Book; receiver: Book }) {
  const [amount, sent, received] = useWatch({
    control: form.control,
    name: ["amount", "sender_category", "receiver_category"],
  });
  const total = parseMoney(amount);
  const from = useGroupLabel(sender.id, sent);
  const to = useGroupLabel(receiver.id, received);
  return (
    <p role="status" className="text-sm empty:sr-only">
      {total && from && to && sender.id !== receiver.id
        ? `Sai R$\u00a0${formatMoney(total)} de ${sender.name} (${from}) e entra em ${receiver.name} (${to}).`
        : null}
    </p>
  );
}

function useGroupLabel(bookId: string, categoryId: string) {
  const { data } = useCatalog(bookId);
  const category = data?.categories.find(({ id }) => id === categoryId);
  return category && entryGroups[category.group].label;
}
