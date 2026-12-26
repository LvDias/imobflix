"use client";

import { useEffect, useEffectEvent, useInsertionEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useFieldArray, useForm, useWatch } from "react-hook-form";
import { businessDate, isValidDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { useSheetPlace } from "@/components/shared/form-sheet";
import { formatMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Input } from "@/components/ui/input";
import { NativeSelectOption } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import type { Book } from "../../shared/api/use-books";
import { useCatalog, type Catalog } from "../../shared/api/use-catalog";
import { BookPicker } from "../../shared/components/book-picker";
import { CategoriesFailure } from "../../shared/components/categories-failure";
import { CategoryChoices } from "../../shared/components/choices";
import { BlockSkeleton } from "../../shared/components/finance-block";
import { NoCategories } from "../../shared/components/no-categories";
import { QuestionAsked, RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { SelectField } from "../../shared/components/select-field";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { isTooLow } from "../../shared/installments";
import {
  confirmCommission,
  similarIncomeKey,
  similarIncomeOf,
  useSimilarIncome,
  type Commission,
  type Confirmation,
} from "../api/commissions";
import { equalParts } from "../parts";
import { confirmationSchema, differenceOf, readTimes, type ConfirmationInput } from "../schemas/confirmation";
import { confirmationText, confirmed, leftToSettleText, similarIncomeAsked } from "../texts";
import { DifferenceDialog, type Difference } from "./difference-dialog";
import { PartList, type ReviewFormReturn } from "./part-list";
import { SimilarIncomeQuestion } from "./similar-income";

const suggestedCategory = "Vendas diretas";

export function ReviewForm({
  commission,
  books,
  headingRef,
  onClose,
}: {
  commission: Commission;
  books: Book[];
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const router = useRouter();
  const { livro, href } = useFinanceAddress();
  const form: ReviewFormReturn = useForm<ConfirmationInput, unknown, Confirmation>({
    resolver: zodResolver(confirmationSchema),
    defaultValues: {
      book: (books.find(({ id }) => id === livro) ?? books[0]).id,
      amount: formatMoney(commission.fee),
      category: "",
      installments: "1",
      date: businessDate(),
      parts: [],
    },
  });
  const { control } = form;
  const parts = useFieldArray({ control, name: "parts" });
  const [bookId, amount, installments, date] = useWatch({
    control,
    name: ["book", "amount", "installments", "date"],
  });
  const [knownBooks] = useState(books);
  const book = knownBooks.find(({ id }) => id === bookId) ?? knownBooks[0];
  const { isPending: categoriesArriving } = useCatalog(book.id);
  const edited = useRef({ amounts: false, dates: false });
  const divided = useRef(commission.fee);
  const wrapper = useRef<HTMLDivElement>(null);
  const partsRef = useRef<HTMLHeadingElement>(null);
  const agreed = useRef<string>(undefined);
  const [difference, setDifference] = useState<Difference>();
  const client = useQueryClient();
  const placeOf = useSheetPlace();
  const otherIncome = useRef<string>(undefined);
  const similarIncome = useSimilarIncome(book.id, commission.id);
  // Each answer asks from the start, also about the same income.
  const [{ asked, isSame }, setQuestion] = useState({ asked: 0, isSame: false });
  const asksAboutIncome = similarIncome && books.some(({ id }) => id === book.id);
  // Closing the sheet or choosing another book, and not leaving the page: the steps to follow are on another one.
  useInsertionEffect(
    () => () => client.removeQueries({ queryKey: similarIncomeKey(book.id, commission.id) }),
    [book.id, client, commission.id],
  );

  const count = readTimes(installments);
  const total = parseMoney(amount);

  const isDivided = () => {
    const values = form.getValues();
    return (
      readTimes(values.installments) === Math.max(1, values.parts.length) &&
      parseMoney(values.amount) === divided.current &&
      (values.parts.length === 0 || values.parts[0].date === values.date)
    );
  };
  const divide = ({ keep }: { keep: boolean }) => {
    const values = form.getValues();
    const [cents, times] = [parseMoney(values.amount), readTimes(values.installments)];
    if (!cents || !times || !isValidDate(values.date) || isTooLow(cents, times)) return;
    divided.current = cents;
    if (times === 1) return parts.replace([]);
    const equal = equalParts(cents, times, values.date);
    const keeps = keep && values.parts.length === times ? edited.current : { amounts: false, dates: false };
    edited.current = { ...keeps };
    parts.replace(
      equal.map((part, index) => ({
        date: keeps.dates && index > 0 ? values.parts[index].date : part.date,
        amount: keeps.amounts ? values.parts[index].amount : part.amount,
      })),
    );
  };

  const save = async (body: Confirmation) => {
    const saved = await confirmCommission(commission.id, {
      ...body,
      accepts_difference: agreed.current === JSON.stringify(body),
      ...(otherIncome.current && { similar_income_id: otherIncome.current }),
    }).catch((error: unknown) => {
      const income = similarIncomeOf(error);
      if (!income) throw error;
      const place = placeOf();
      // Under a book that is no longer the one of the form nobody would see it, and it would stay in the memory.
      const isSameBook = form.getValues("book") === body.book;
      if (place === "shown" && !isSameBook) {
        const error = { code: "refused", message: similarIncomeAsked, field: null };
        throw new ApiError(new Response(null, { status: 409 }), { error });
      }
      if ((place === "shown" || place === "hidden") && isSameBook) {
        client.setQueryData(similarIncomeKey(body.book, commission.id), income);
        setQuestion((last) => ({ asked: last.asked + 1, isSame: false }));
      }
      throw new QuestionAsked(similarIncomeAsked);
    });
    const text = confirmationText(saved, body);
    const isAsAsked = text === confirmed;
    const isLeftToSettle = isAsAsked && isSame && similarIncome?.status === "settled";
    return { saved, isAsAsked, text: isLeftToSettle ? leftToSettleText(body, similarIncome) : text };
  };

  const askAboutDifference = (event: React.FormEvent) => {
    const { data } = confirmationSchema.safeParse(form.getValues());
    const found = data && differenceOf(data);
    if (!found || agreed.current === JSON.stringify(data)) return;
    event.preventDefault();
    event.stopPropagation();
    setDifference(found);
  };

  const confirmDifference = () => {
    agreed.current = JSON.stringify(confirmationSchema.parse(form.getValues()));
    wrapper.current?.querySelector("form")?.requestSubmit();
  };

  const confirmOtherIncome = () => {
    otherIncome.current = similarIncome?.id;
    const button = wrapper.current?.querySelector<HTMLButtonElement>("[type=submit]");
    // The question leaves with the button that was pressed.
    button?.focus();
    button?.form?.requestSubmit();
  };

  return (
    <div ref={wrapper} onSubmitCapture={askAboutDifference}>
      <RecordForm
        form={form}
        recordId={commission.id}
        onSave={save}
        done={({ text }) => text}
        doneTone={({ isAsAsked }) => (isAsAsked ? "success" : "warning")}
        doneAction={({ saved }) => {
          if (saved.status !== "confirmed" || !saved.book) return undefined;
          const address = href("/financeiro/lancamentos", { livro: saved.book.id, comissao: saved.id });
          return { label: "Ver lançamentos", onClick: () => router.push(address) };
        }}
        saveLabel="Confirmar comissão"
        arriving={categoriesArriving ? ["category"] : []}
        headingRef={headingRef}
        onClose={onClose}
      >
        {asksAboutIncome && (
          <SimilarIncomeQuestion
            key={asked}
            income={similarIncome}
            book={book}
            isSame={isSame}
            onSame={(next) => {
              // The last answer is the one that counts: "É outro dinheiro" may have been sent, and failed.
              otherIncome.current = undefined;
              setQuestion({ asked, isSame: next });
            }}
            onOther={confirmOtherIncome}
          />
        )}
        <BookPicker
          books={knownBooks}
          book={book}
          onChange={(next) => {
            form.setValue("category", "");
            form.setValue("book", next, { shouldDirty: true });
          }}
        />
        <FormField
          label="Valor da comissão em reais"
          error={form.formState.errors.amount?.message}
          help={total !== commission.fee && `O valor no negócio continua R$\u00a0${formatMoney(commission.fee)}.`}
        >
          {(field) => (
            <MoneyField
              {...field}
              {...form.register("amount", {
                onChange: () => {
                  if (!isDivided()) divide({ keep: true });
                },
              })}
              className="text-lg md:text-lg"
            />
          )}
        </FormField>
        <CategoryOfBook key={book.id} bookId={book.id} form={form} />
        <div className="grid grid-cols-1 items-start gap-x-2 gap-y-6 min-[360px]:grid-cols-2">
          <FormField label="Receber em" error={form.formState.errors.installments?.message}>
            {(field) => (
              <div className="relative">
                <Input
                  {...field}
                  {...form.register("installments", {
                    onChange: () => {
                      if (!isDivided()) divide({ keep: true });
                    },
                  })}
                  autoComplete="off"
                  inputMode="numeric"
                  className="pr-16 tabular-nums"
                />
                <span className="pointer-events-none absolute inset-y-0 right-3 flex items-center text-base text-muted-foreground md:text-sm">
                  {count === 1 ? "vez" : "vezes"}
                </span>
              </div>
            )}
          </FormField>
          <Controller
            control={control}
            name="date"
            render={({ field, fieldState }) => (
              <DateField
                {...field}
                label={count && count > 1 ? "Data da 1ª parcela" : "Data"}
                error={fieldState.error?.message}
                onChange={(next) => {
                  field.onChange(next);
                  if (next !== date) divide({ keep: true });
                }}
              />
            )}
          />
        </div>
        {parts.fields.length > 0 && (!count || count === parts.fields.length) && (
          <PartList
            form={form}
            ids={parts.fields.map(({ id }) => id)}
            headingRef={partsRef}
            onAmount={() => {
              edited.current.amounts = true;
            }}
            onDate={(index, next) => {
              if (index === 0) form.setValue("date", next, { shouldDirty: true, shouldValidate: form.formState.isSubmitted });
              else edited.current.dates = true;
            }}
            onDivide={() => divide({ keep: false })}
          />
        )}
        {count && (
          <p className="text-sm wrap-anywhere">
            Cria {count === 1 ? "1 receita" : `${count} receitas`} aguardando no livro {book.name}. Quando receber, em
            Lançamentos, toque em Marcar como efetivado.
          </p>
        )}
      </RecordForm>
      <DifferenceDialog
        difference={difference}
        onClose={() => setDifference(undefined)}
        onConfirm={confirmDifference}
        partsRef={partsRef}
      />
    </div>
  );
}

function CategoryOfBook({ bookId, form }: { bookId: string; form: ReviewFormReturn }) {
  const query = useCatalog(bookId);
  if (query.data) return <CategoryField form={form} catalog={query.data} />;
  if (query.isPending) {
    return (
      <BlockSkeleton>
        <Skeleton className="h-16 w-full" />
      </BlockSkeleton>
    );
  }
  return <CategoriesFailure control={form.control} query={query} />;
}

function CategoryField({ form, catalog: { categories } }: { form: ReviewFormReturn; catalog: Catalog }) {
  const income = categories.filter(({ group }) => group === "income");
  const suggest = useEffectEvent(() => {
    const suggested = income.find(({ name }) => name === suggestedCategory);
    if (!suggested || form.getValues("category")) return;
    form.register("category");
    form.resetField("category", { defaultValue: suggested.id });
  });
  useEffect(() => suggest(), []);

  if (income.length === 0) return <NoCategories group="income" />;
  return (
    <SelectField form={form} name="category" label="Categoria">
      <NativeSelectOption value="">Escolha uma categoria</NativeSelectOption>
      <CategoryChoices categories={income} groups={["income"]} />
    </SelectField>
  );
}
