"use client";

import { useEffect, useEffectEvent } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { useFormSteps } from "@/components/shared/form-steps";
import { useBooks, type Book } from "../../shared/api/use-books";
import { useCatalog } from "../../shared/api/use-catalog";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { registerPersonalMoney } from "../api/transfers";
import { statusFor } from "../options";
import {
  sideOf,
  transferFieldNames,
  transferInput,
  transferSchema,
  type TransferInput,
  type TransferOutput,
} from "../../shared/schemas/transfer";
import { companyContribution, personalExpense } from "../../shared/suggestions";
import { AmountField, EntryDateField, NoteField, StatusField } from "./common-fields";
import {
  senderGroups,
  SideFields,
  useCategoriesArriving,
  type TransferFormReturn,
} from "../../shared/components/side-fields";

const fieldsOfSteps = [
  ["amount", "description", "date", "expense_category", "expense_subcategory"],
  ["sender_book", "sender_category", "receiver_category", "status", "note"],
] as const;

export function PersonalMoneyForm({
  book,
  headingRef,
  onClose,
}: {
  book: Book;
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const { data: books = [] } = useBooks();
  const personalBooks = books.filter(({ kind }) => kind === "personal");
  const actionId = useActionId();
  const form: TransferFormReturn = useForm<TransferInput, unknown, TransferOutput>({
    resolver: zodResolver(transferSchema),
    defaultValues: transferInput(
      { amount: "", date: businessDate(), status: "", description: "" },
      { receiver: { book: book.id }, expense: { book: book.id } },
    ),
  });
  const steps = useFormSteps(form, fieldsOfSteps);
  const [senderId, senderCategory, date, status] = useWatch({
    control: form.control,
    name: ["sender_book", "sender_category", "date", "status"],
  });
  const sender = personalBooks.find(({ id }) => id === senderId);
  const arriving = useCategoriesArriving({ expense: book.id, receiver: book.id, sender: sender?.id });
  const focusAmount = useEffectEvent(() => form.setFocus("amount"));
  useEffect(() => focusAmount(), []);

  const expense = (
    <>
      <p className="text-sm">
        Cria um gasto da empresa e um aporte seu, do mesmo valor. O saldo da empresa não muda.
      </p>
      <AmountField form={form} />
      <TextField form={form} name="description" label="Descrição" />
      <EntryDateField control={form.control} />
      <SideFields
        form={form}
        part="expense"
        bookId={book.id}
        groups={["expense"]}
        categoryLabel="Categoria do gasto"
        withSubcategory
      />
    </>
  );
  const origin = (
    <>
      {personalBooks.length > 0 && (
        <SelectField
          form={form}
          name="sender_book"
          label="Livro pessoal de onde saiu (opcional)"
          help={sender && <SenderHelp sender={sender} categoryId={senderCategory} />}
          onChange={() => form.setValue("sender_category", "")}
          options={optionsOf(personalBooks)}
          emptyLabel="Não informar"
        />
      )}
      {sender ? (
        <SideFields
          key={sender.id}
          form={form}
          part="sender"
          bookId={sender.id}
          groups={senderGroups}
          categoryLabel={`Categoria em ${sender.name}`}
          suggestion={personalExpense}
          hideSuggested
        />
      ) : (
        <p className="text-sm">O aporte aparece em Conciliação, para você parear com o livro pessoal.</p>
      )}
      <SideFields
        form={form}
        part="receiver"
        bookId={book.id}
        groups={["contribution"]}
        categoryLabel="Categoria do aporte"
        suggestion={companyContribution}
        hideSuggested
      />
      <StatusField
        value={statusFor({ status, date, source: "" })}
        onChange={(next) => form.setValue("status", next, { shouldDirty: true })}
        error={form.formState.errors.status?.message}
      />
      <NoteField form={form} />
    </>
  );

  return (
    <RecordForm
      form={form}
      onSave={(values) => {
        const { amount, date, description, status, note } = values;
        const companySide = (part: "expense" | "receiver") => {
          const { category, subcategory } = sideOf(values, part);
          return { category, subcategory };
        };
        const content = {
          book: book.id,
          amount,
          date,
          description,
          status,
          note,
          expense: companySide("expense"),
          receiver: companySide("receiver"),
          sender: values.sender_book ? { book: values.sender_book, ...sideOf(values, "sender") } : null,
        };
        return registerPersonalMoney({ ...content, action_id: actionId(content) });
      }}
      done="Gasto e aporte registrados."
      fieldNames={transferFieldNames}
      arriving={arriving}
      headingRef={headingRef}
      onClose={onClose}
      steps={{
        control: steps,
        items: [
          { title: "O gasto", content: expense },
          { title: "Livro pessoal e situação", content: origin },
        ],
      }}
    />
  );
}

function SenderHelp({ sender, categoryId }: { sender: Book; categoryId: string }) {
  const { data } = useCatalog(sender.id);
  const category = data?.categories.find(({ id }) => id === categoryId);
  return `O gasto também aparece em ${sender.name}${category ? `, na categoria ${category.name}` : ""}.`;
}
