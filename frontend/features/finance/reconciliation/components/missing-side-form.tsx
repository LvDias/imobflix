"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import { formatMoney } from "@/components/shared/money";
import type { Entry } from "../../shared/api/entry-invoice";
import type { Book } from "../../shared/api/use-books";
import { useCatalog } from "../../shared/api/use-catalog";
import { EntryAmount } from "../../shared/components/entry-amount";
import { Fact, Facts } from "../../shared/components/facts";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import {
  receiverGroups,
  senderGroups,
  SideFields,
  useCategoriesArriving,
  type TransferFormReturn,
} from "../../shared/components/side-fields";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { shownDate } from "../../shared/periods";
import {
  sideOf,
  transferFieldNames,
  transferInput,
  transferSchema,
  type TransferInput,
  type TransferOutput,
} from "../../shared/schemas/transfer";
import { suggestedCategories, suggestedDescription } from "../../shared/suggestions";
import { registerMissingSide } from "../api/reconciliation";
import { oneOf } from "../texts";

export function MissingSideForm({
  entry,
  company,
  personal,
  headingRef,
  onCreated,
  onClose,
}: {
  entry: Entry;
  company: Book;
  personal: Book;
  headingRef: HeadingRef;
  onCreated: () => void;
  onClose: () => void;
}) {
  const actionId = useActionId();
  const isWithdrawal = entry.group === "withdrawal";
  const part = isWithdrawal ? "receiver" : "sender";
  const [sender, receiver] = isWithdrawal ? [company, personal] : [personal, company];
  const form: TransferFormReturn = useForm<TransferInput, unknown, TransferOutput>({
    resolver: zodResolver(transferSchema),
    defaultValues: transferInput(
      {
        amount: formatMoney(entry.amount),
        date: entry.date,
        status: entry.status,
        description: suggestedDescription(sender, receiver),
      },
      { [part]: { book: personal.id } },
    ),
  });
  const categoryId = useWatch({ control: form.control, name: `${part}_category` });
  const { data: catalog } = useCatalog(personal.id);
  const arriving = useCategoriesArriving({ [part]: personal.id });
  const chosen = catalog?.categories.find(({ id }) => id === categoryId)?.group;

  return (
    <RecordForm
      form={form}
      onSave={async (values) => {
        const content = {
          description: values.description,
          side: { book: personal.id, ...sideOf(values, part) },
        };
        await registerMissingSide(company.id, entry, { ...content, action_id: actionId(content) });
        onCreated();
      }}
      done="Lançamento criado e pareado."
      fieldNames={transferFieldNames}
      arriving={arriving}
      saveLabel="Criar e parear"
      headingRef={headingRef}
      onClose={onClose}
    >
      <p className="text-sm wrap-anywhere">
        Cria {oneOf[chosen ?? (isWithdrawal ? "income" : "expense")]} de R$&nbsp;{formatMoney(entry.amount)} em{" "}
        {personal.name} e liga os dois.
      </p>
      <Facts>
        <Fact label="Na empresa">{entry.description}</Fact>
        <Fact label="Valor">
          <EntryAmount entry={entry} />
        </Fact>
        <Fact label="Data">{shownDate(entry.date)}</Fact>
      </Facts>
      <SideFields
        form={form}
        part={part}
        bookId={personal.id}
        groups={isWithdrawal ? receiverGroups : senderGroups}
        categoryLabel="Categoria"
        accountLabel="Conta bancária (opcional)"
        suggestion={suggestedCategories(sender, receiver)[part]}
      />
      <TextField form={form} name="description" label="Descrição" />
    </RecordForm>
  );
}
