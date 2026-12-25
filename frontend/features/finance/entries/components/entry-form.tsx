"use client";

import { useEffect, useEffectEvent, useId, useRef, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown } from "lucide-react";
import { useQueryState } from "nuqs";
import { cn } from "cn";
import { Controller, useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";
import { businessDate, isValidDate } from "@/components/shared/business-date";
import { useLeaveSheetFor } from "@/components/shared/form-sheet";
import { formatMoney, parseMoney } from "@/components/shared/money";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { NativeSelectOption } from "@/components/ui/native-select";
import { useMediaQuery } from "@/lib/use-media-query";
import type { EntryGroup } from "../../shared/amounts";
import type { Entry } from "../../shared/api/entry-invoice";
import { useBooks, type Book } from "../../shared/api/use-books";
import type { Catalog } from "../../shared/api/use-catalog";
import { ExternalReference } from "../../shared/components/external-reference";
import { InvoiceOfEntry } from "../../shared/components/invoice-of-entry";
import { NoCategories } from "../../shared/components/no-categories";
import { RecordForm, type Removal } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { installmentsText, readInstallments } from "../../shared/installments";
import { periodLabel, shownDate, type Period } from "../../shared/periods";
import { entryStatuses } from "../../shared/statuses";
import { registerEntry, removeEntry, updateEntry, type EntryStatus, type RemovalScope } from "../api/entries";
import { lastSource, rememberAccount } from "../last-account";
import {
  cardIn,
  cardStatusOptions,
  frequencies,
  methods,
  sourceOf,
  statusFor,
  statusOptions,
  subcategoriesOf,
  typeOptions,
  withCurrent,
} from "../options";
import { entrySchema, type EntryInput, type EntryOutput } from "../schemas/entry";
import { AmountField, EntryDateField, inlineOptions, NoteField, StatusField } from "./common-fields";
import { SourceChoices } from "./entry-filters";
import type { TransferDraft } from "./transfer-form";
import { CategoryChoices, Choices } from "../../shared/components/choices";

export type EntryDraft = Pick<EntryInput, "type" | "date" | "source">;

type Form = UseFormReturn<EntryInput, unknown, EntryOutput>;

const fieldNames = { account: "source", card: "source" };
const placeFields = ["source", "date", "status"] as const;
const detailFields = ["subcategory", "payment_method", "installments", "frequency", "note"] as const;
const cardHelp = "O gasto conta no mês da compra, mesmo que a fatura vença depois.";
const cardStatusHelp = "Fica aguardando até você registrar o pagamento da fatura.";
const plannedHelp =
  "Informe em Data quando você espera receber. Em Conta ou cartão, deixe Sem conta até o dinheiro cair. Se entrou com outro valor, volte o Valor para o que você espera receber.";

function defaultsOf(entry: Entry | undefined, draft: EntryDraft | undefined, startingSource: string): EntryInput {
  if (!entry) {
    return {
      type: draft?.type ?? "expense",
      amount: "",
      description: "",
      category: "",
      source: draft?.source ?? startingSource,
      date: draft?.date ?? businessDate(),
      status: "",
      subcategory: "",
      payment_method: "pix",
      split: false,
      installments: "",
      frequency: "once",
      note: "",
    };
  }
  return {
    type: entry.group,
    amount: formatMoney(entry.amount),
    description: entry.description,
    category: entry.category.id,
    source: sourceOf(entry),
    date: entry.date,
    status: entry.status,
    subcategory: entry.subcategory?.id ?? "",
    payment_method: entry.card ? "pix" : entry.payment_method,
    split: false,
    installments: "",
    frequency: entry.frequency,
    note: entry.note ?? "",
  };
}

export function EntryForm({
  book,
  period,
  catalog,
  entry,
  draft,
  headingRef,
  onClose,
  onAnother,
  onTransfer,
}: {
  book: Book;
  period: Period;
  catalog: Catalog;
  entry?: Entry;
  draft?: EntryDraft;
  headingRef: HeadingRef;
  onClose: () => void;
  onAnother: (draft: EntryDraft) => void;
  onTransfer: (draft: TransferDraft) => void;
}) {
  const router = useRouter();
  const { href } = useFinanceAddress();
  const { data: books = [] } = useBooks();
  const actionId = useActionId();
  const submittedByAnother = useRef(false);
  const another = useRef(false);
  const [notice, setNotice] = useState("");
  const form: Form = useForm<EntryInput, unknown, EntryOutput>({
    resolver: zodResolver(entrySchema),
    defaultValues: defaultsOf(entry, draft, lastSource(book.id, catalog)),
  });
  const { isDirty } = useFormState({ control: form.control });
  const [wide] = useState(useMediaQuery("(min-width: 768px)"));
  const [type, split] = useWatch({ control: form.control, name: ["type", "split"] });
  const removal = useEntryRemoval(book.id, entry);
  // Only when the form opens: Next runs the effect again when the person comes back to the page, where the sheet, or its
  // failure, takes the focus.
  const hasOpened = useRef(false);
  const focusAmount = useEffectEvent(() => {
    if (!entry && !hasOpened.current) form.setFocus("amount");
    hasOpened.current = true;
  });
  useEffect(() => focusAmount(), []);

  const categories = withCurrentCategory(catalog, entry);
  const hasCategories = categories.some(({ group }) => group === type);
  const seesAnotherBook = books.length > 1;

  const save = async ({ fields, installments }: EntryOutput) => {
    another.current = submittedByAnother.current;
    const saved = entry
      ? [await updateEntry(book.id, entry, fields)]
      : await registerEntry(book.id, { ...fields, installments, action_id: actionId({ fields, installments }) });
    rememberAccount(book.id, fields.account);
    return saved;
  };
  const monthOf = ([{ date }]: Entry[]) => {
    const [year, month] = date.split("-").map(Number);
    return { year, month, wholeYear: false };
  };
  const isElsewhere = (saved: Entry[]) => {
    const { year, month } = monthOf(saved);
    return year !== period.year || (!period.wholeYear && month !== period.month);
  };

  const changeType = (next: EntryGroup) => {
    const cleared = [];
    if (form.getValues("category")) cleared.push("Escolha a categoria de novo.");
    if (next !== "expense" && cardIn(form.getValues("source"))) {
      form.setValue("source", "", { shouldDirty: true });
      cleared.push("Conta ou cartão voltou para Sem conta.");
    }
    form.setValue("type", next, { shouldDirty: true });
    form.setValue("category", "", { shouldDirty: true });
    form.setValue("subcategory", "", { shouldDirty: true });
    setNotice(cleared.join(" "));
  };

  return (
    <div
      onSubmitCapture={({ nativeEvent }) => {
        submittedByAnother.current = nativeEvent instanceof SubmitEvent && nativeEvent.submitter === null;
      }}
    >
      <RecordForm
        form={form}
        onSave={save}
        done={(saved) =>
          isElsewhere(saved) ? `Lançamento salvo em ${periodLabel(monthOf(saved))}.` : "Lançamento salvo."
        }
        doneAction={(saved) => {
          if (!isElsewhere(saved)) return undefined;
          const { year, month } = monthOf(saved);
          const address = href("/financeiro/lancamentos", { ano: String(year), mes: String(month) });
          return { label: "Ver", onClick: () => router.push(address) };
        }}
        fieldNames={fieldNames}
        removal={removal}
        headingRef={headingRef}
        onClose={onClose}
        onSaved={() => {
          const { type, date, source } = form.getValues();
          if (another.current) onAnother({ type, date, source });
          else onClose();
        }}
      >
        <p role="status" className="sr-only">
          {notice}
        </p>
        {entry?.installment && <p className="text-sm">A alteração vale só para esta parcela.</p>}
        <div className="space-y-2">
          <RadioField
            legend="Tipo"
            className={inlineOptions}
            value={type}
            onValueChange={(next) => changeType(next as EntryGroup)}
            options={typeOptions}
          />
          {type === "redemption" && (
            <p className="text-sm text-muted-foreground">
              Informe só o valor que você tinha investido. O que rendeu entra em outro lançamento, como Receita.
            </p>
          )}
          {!entry && seesAnotherBook && (type === "contribution" || type === "withdrawal") && (
            <p className="text-sm text-muted-foreground">
              É dinheiro entre um livro seu e outro?{" "}
              <button
                type="button"
                className="rounded-sm text-primary underline"
                onClick={() => {
                  const { amount, date, description } = form.getValues();
                  onTransfer({ amount, date, description, direction: type });
                }}
              >
                Registre como transferência
              </button>
              , para aparecer nos dois.
            </p>
          )}
        </div>
        <AmountField form={form} label={split ? "Valor total em reais" : undefined} />
        <TextField form={form} name="description" label="Descrição" />
        {hasCategories ? (
          <SelectField
            form={form}
            name="category"
            label="Categoria"
            onChange={(category) => {
              const fits = subcategoriesOf(catalog, category).some(({ id }) => id === form.getValues("subcategory"));
              if (!fits) form.setValue("subcategory", "", { shouldDirty: true });
            }}
          >
            <NativeSelectOption value="">Escolha uma categoria</NativeSelectOption>
            <CategoryChoices categories={categories} groups={[type]} />
          </SelectField>
        ) : (
          <NoCategories group={type} />
        )}
        <Folded
          form={form}
          names={placeFields}
          alwaysOpen={wide || entry !== undefined}
          label={(open) => (
            <>
              <Filled form={form} catalog={catalog} />
              <span className="font-semibold">{open ? "Ocultar" : "Mudar"}</span>
            </>
          )}
        >
          <Place form={form} catalog={catalog} entry={entry} />
        </Folded>
        <Folded
          form={form}
          names={detailFields}
          label={() => (
            <span className="min-w-0 flex-1 wrap-anywhere">
              <span className="block font-semibold">Mais detalhes</span>
              <FilledDetails form={form} catalog={catalog} entry={entry} />
            </span>
          )}
        >
          <Details form={form} catalog={catalog} entry={entry} />
        </Folded>
        {entry?.card && (
          <InvoiceOfEntry bookId={book.id} entry={entry} headingRef={headingRef} onMoved={onClose} unsaved={isDirty} folded />
        )}
        <ExternalReference text={entry?.external_reference} />
        {!entry && (
          <Button
            type="button"
            variant="outline"
            className="h-11 w-full"
            onClick={(event) => event.currentTarget.form?.requestSubmit()}
          >
            Salvar e lançar outro
          </Button>
        )}
      </RecordForm>
    </div>
  );
}

function withCurrentCategory({ categories }: Catalog, entry: Entry | undefined) {
  if (!entry || categories.some(({ id }) => id === entry.category.id)) return categories;
  return [...categories, { ...entry.category, group: entry.group, version: 0 }];
}

function useEntryRemoval(bookId: string, entry: Entry | undefined): Removal<Entry[]> | undefined {
  const [scope, setScope] = useState<RemovalScope>("one");
  if (!entry) return undefined;
  return {
    label: "Excluir",
    title: "Excluir este lançamento?",
    description: `Ele sai de todos os totais, e não dá para desfazer. Se ele só não aconteceu, mude a situação para Cancelado e mantenha o histórico.${
      entry.origin === "commission" ? " A comissão não volta para A revisar." : ""
    }`,
    choice: entry.installment && (
      <RadioField
        legend="O que excluir"
        className="gap-0"
        value={scope}
        onValueChange={(next) => setScope(next as RemovalScope)}
        options={[
          { value: "one", label: "Só esta" },
          {
            value: "following",
            label: "Esta e as próximas",
            description:
              "Exclui só as que estão aguardando. As efetivadas, as ligadas a uma transferência e as de fatura paga continuam.",
          },
        ]}
      />
    ),
    confirmLabel: "Excluir lançamento",
    run: () => removeEntry(bookId, entry, scope),
    done: ({ length }) => {
      if (scope === "one") return "Lançamento excluído.";
      return length === 1 ? "1 parcela excluída." : `${length} parcelas excluídas.`;
    },
  };
}

// One button that says what is already filled, over the fields. An error in one of them opens it.
function Folded({
  form,
  names,
  alwaysOpen = false,
  label,
  children,
}: {
  form: Form;
  names: readonly (keyof EntryInput)[];
  alwaysOpen?: boolean;
  label: (open: boolean) => React.ReactNode;
  children: React.ReactNode;
}) {
  const id = useId();
  const [open, setOpen] = useState(alwaysOpen);
  const contentRef = useRef<HTMLDivElement>(null);
  const { errors } = useFormState({ control: form.control });
  const hasError = names.some((name) => errors[name]);
  if (hasError && !open) setOpen(true);

  useEffect(() => {
    if (!hasError || document.activeElement?.matches("[aria-invalid=true]")) return;
    contentRef.current?.querySelector<HTMLElement>("[aria-invalid=true]")?.focus();
  }, [hasError]);

  return (
    <div className="space-y-6">
      {!alwaysOpen && (
        <Button
          type="button"
          variant="outline"
          className="h-auto min-h-11 w-full justify-between gap-3 py-2 text-left font-normal whitespace-normal"
          aria-expanded={open}
          aria-controls={id}
          onClick={() => setOpen(!open)}
        >
          {label(open)}
          <ChevronDown className={cn("shrink-0", open && "rotate-180")} aria-hidden />
        </Button>
      )}
      <div id={id} ref={contentRef} data-kept-hidden hidden={!open} className="space-y-6">
        {children}
      </div>
    </div>
  );
}

function Filled({ form, catalog: { accounts, cards } }: { form: Form; catalog: Catalog }) {
  const [date, source, status] = useWatch({ control: form.control, name: ["date", "source", "status"] });
  const day = date === businessDate() ? "Hoje" : isValidDate(date) ? shownDate(date) : "Sem data";
  const [chosen] = [
    ...accounts.filter((account) => sourceOf({ account }) === source),
    ...cards.filter((card) => sourceOf({ card }) === source),
  ];
  return (
    <span className="min-w-0 flex-1 wrap-anywhere">
      {[day, chosen?.name ?? "Sem conta", entryStatuses[statusFor({ status, date, source })].label].join(" · ")}
    </span>
  );
}

function useSubcategories(form: Form, catalog: Catalog, entry: Entry | undefined) {
  const category = useWatch({ control: form.control, name: "category" });
  return withCurrent(
    category ? subcategoriesOf(catalog, category) : [],
    category === entry?.category.id ? entry?.subcategory : undefined,
  );
}

function FilledDetails({ form, catalog, entry }: { form: Form; catalog: Catalog; entry?: Entry }) {
  const [source, subcategory, method, split, installments, frequency, note] = useWatch({
    control: form.control,
    name: ["source", "subcategory", "payment_method", "split", "installments", "frequency", "note"],
  });
  const chosen = useSubcategories(form, catalog, entry).find(({ id }) => id === subcategory);
  const shownMethod = cardIn(source) ? "credit_card" : method;
  const count = split && readInstallments(installments);
  return (
    <span className="block text-muted-foreground">
      {[
        chosen?.name,
        methods.find(({ value }) => value === shownMethod)?.label,
        count && `${count} parcelas`,
        frequency !== "once" && frequencies.find(({ value }) => value === frequency)?.label,
        note.trim() && "com observação",
      ]
        .filter(Boolean)
        .join(" · ")}
    </span>
  );
}

function Place({ form, catalog, entry }: { form: Form; catalog: Catalog; entry?: Entry }) {
  const [type, source, date, status] = useWatch({ control: form.control, name: ["type", "source", "date", "status"] });
  const card = cardIn(source);
  // Settling put in it the day and the account of the money, and the planned date is no longer in the entry. With the account
  // of a wrong statement, the right one would not find the commission.
  const isUndone = entry?.origin === "commission" && entry.status === "settled" && status === "pending";
  const changeStatus = (next: EntryStatus) => {
    form.setValue("status", next, { shouldDirty: true });
    if (entry?.origin !== "commission" || entry.status !== "settled") return;
    const settledIn = sourceOf(entry);
    if (next === "pending") {
      if (date === entry.date) form.setValue("date", "", { shouldDirty: true });
      if (source === settledIn) form.setValue("source", "", { shouldDirty: true });
    } else if (status === "pending") {
      if (!date) form.setValue("date", entry.date, { shouldDirty: true, shouldValidate: true });
      if (!source) form.setValue("source", settledIn, { shouldDirty: true });
    }
  };
  return (
    <>
      <SelectField form={form} name="source" label="Conta ou cartão">
        <NativeSelectOption value="">Sem conta</NativeSelectOption>
        <SourceChoices
          accounts={withCurrent(catalog.accounts, entry?.account)}
          cards={type === "expense" ? withCurrent(catalog.cards, entry?.card) : []}
        />
      </SelectField>
      <EntryDateField control={form.control} help={card ? cardHelp : isUndone ? "O dia em que você espera receber." : undefined} />
      <StatusField
        value={statusFor({ status, date, source })}
        onChange={changeStatus}
        options={card ? cardStatusOptions : statusOptions}
        help={card ? cardStatusHelp : isUndone ? plannedHelp : undefined}
        error={form.formState.errors.status?.message}
      />
    </>
  );
}

function Details({ form, catalog, entry }: { form: Form; catalog: Catalog; entry?: Entry }) {
  const card = cardIn(useWatch({ control: form.control, name: "source" }));
  const subcategories = useSubcategories(form, catalog, entry);
  return (
    <>
      {subcategories.length > 0 && (
        <SelectField
          form={form}
          name="subcategory"
          label="Subcategoria (opcional)"
          options={optionsOf(subcategories)}
          emptyLabel="Nenhuma"
        />
      )}
      {card ? (
        <p className="text-sm">
          <span className="font-semibold">Forma:</span> Cartão de crédito
        </p>
      ) : (
        <SelectField form={form} name="payment_method" label="Forma">
          <Choices options={methods.filter(({ value }) => value !== "credit_card")} />
        </SelectField>
      )}
      {!entry && <Installments form={form} />}
      <SelectField form={form} name="frequency" label="Periodicidade (opcional)" help={<FrequencyHelp />}>
        <Choices options={frequencies} />
      </SelectField>
      <NoteField form={form} />
    </>
  );
}

function FrequencyHelp() {
  const { push } = useRouter();
  const { href } = useFinanceAddress();
  const leaveFor = useLeaveSheetFor();
  const [, setNovo] = useQueryState("novo");
  const charges = href("/financeiro/avisos");
  return (
    <>
      Só para consulta. Não cria outros lançamentos. Para ser avisado todo mês, use{" "}
      <Link
        href={charges}
        onClick={(event) => {
          if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
          event.preventDefault();
          // Closing the sheet takes `novo` out of the address, which would undo a page that is already opening.
          leaveFor(() => void setNovo(null).then(() => push(charges)));
        }}
      >
        Cobranças
      </Link>
      .
    </>
  );
}

function Installments({ form }: { form: Form }) {
  const id = useId();
  const [split, installments, amount, date] = useWatch({
    control: form.control,
    name: ["split", "installments", "amount", "date"],
  });
  const [total, count] = [parseMoney(amount), readInstallments(installments)];
  return (
    <div className="space-y-3">
      <div className="flex items-center gap-2">
        <Controller
          control={form.control}
          name="split"
          render={({ field: { value, onChange, onBlur, ref } }) => (
            <Checkbox
              ref={ref}
              id={id}
              checked={value}
              onCheckedChange={(checked) => onChange(checked === true)}
              onBlur={onBlur}
            />
          )}
        />
        <Label htmlFor={id} className="min-h-11 flex-1">
          Parcelar
        </Label>
      </div>
      {split && <TextField form={form} name="installments" label="Número de parcelas" help="De 2 a 120." numeric />}
      <p role="status" className="text-sm empty:sr-only">
        {split && total && count && isValidDate(date) ? installmentsText(total, count, date) : null}
      </p>
    </div>
  );
}
