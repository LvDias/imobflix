"use client";

import { useRef, useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm } from "react-hook-form";
import { z } from "zod";
import { businessDate, isValidDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { Money } from "@/components/shared/money-text";
import { NativeSelectOption } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import { similarIncomeOf, type SimilarIncome } from "../../commissions/api/commissions";
import { SimilarIncomeQuestion } from "../../commissions/components/similar-income";
import { entryDateSchema } from "../../commissions/schemas/confirmation";
import type { Book } from "../../shared/api/use-books";
import { useCatalog } from "../../shared/api/use-catalog";
import { BookPicker } from "../../shared/components/book-picker";
import { CategoriesFailure } from "../../shared/components/categories-failure";
import { CategoryChoices } from "../../shared/components/choices";
import { BlockSkeleton } from "../../shared/components/finance-block";
import { NoCategories } from "../../shared/components/no-categories";
import { QuestionAsked, RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { answerRentalFee, confirmRentalFee, type RentalFee } from "../api/rental-fees";
import { alreadyThere } from "../texts";

const schema = z.object({
  book: z.string(),
  category: z.string().min(1, "Escolha uma categoria."),
  date: entryDateSchema.refine((date) => !isValidDate(date) || date <= businessDate(), "Use hoje ou um dia que já passou."),
  account: z.string().transform((account) => account || null),
});

const ofFee = {
  waits: "A taxa ainda não foi confirmada. Se for o mesmo dinheiro, ela contaria duas vezes.",
  same: "É esta taxa",
};

export function ConfirmForm({
  fee,
  books,
  headingRef,
  onClose,
}: {
  fee: RentalFee;
  books: Book[];
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const { livro } = useFinanceAddress();
  // The sheet may outlive the access to one of them.
  const [knownBooks] = useState(books);
  const [book, setBook] = useState(knownBooks.find(({ id }) => id === livro) ?? knownBooks[0]);
  const form = useForm({
    resolver: zodResolver(schema),
    defaultValues: { book: book.id, category: "", date: fee.happened_on ?? businessDate(), account: "" },
  });
  const catalog = useCatalog(book.id);
  const income = catalog.data?.categories.filter(({ group }) => group === "income");
  const wrapper = useRef<HTMLDivElement>(null);
  // Each answer asks from the start, also about the same income.
  const [question, setQuestion] = useState<{ income: SimilarIncome; asked: number }>();
  const otherIncome = useRef<string>(undefined);
  const isSame = useRef(false);

  const save = async (fields: z.output<typeof schema>) => {
    const closesOnly = isSame.current;
    // "Confirmar taxa" after a failure of the other answer confirms.
    isSame.current = false;
    if (closesOnly) return answerRentalFee(fee, "already_recorded");
    return confirmRentalFee(fee.id, {
      ...fields,
      amount: fee.amount,
      ...(otherIncome.current && { similar_income_id: otherIncome.current }),
    }).catch((error: unknown) => {
      const found = similarIncomeOf(error);
      if (!found) throw error;
      // Of a book that is no longer the one of the form there is nothing to ask.
      if (form.getValues("book") === fields.book) setQuestion((last) => ({ income: found, asked: (last?.asked ?? 0) + 1 }));
      throw new QuestionAsked("A taxa não foi confirmada: o livro já tem uma receita parecida. Abra de novo para conferir.");
    });
  };

  const submit = () => {
    const button = wrapper.current?.querySelector<HTMLButtonElement>("[type=submit]");
    // The question may leave with the button that was pressed.
    button?.focus();
    button?.form?.requestSubmit();
  };

  return (
    <div ref={wrapper}>
      <RecordForm
        form={form}
        recordId={fee.id}
        onSave={save}
        done={(saved) => (saved.book ? "Taxa confirmada." : alreadyThere)}
        saveLabel="Confirmar taxa"
        arriving={catalog.isPending ? ["category"] : []}
        headingRef={headingRef}
        onClose={onClose}
      >
        {question && (
          <SimilarIncomeQuestion
            key={question.asked}
            income={question.income}
            // The entry of a removed record may be in another book.
            book={knownBooks.find(({ id }) => id === question.income.book_id) ?? book}
            texts={
              question.income.amount === fee.amount
                ? ofFee
                : { ...ofFee, waits: `${ofFee.waits} O valor no livro é outro: se for esta taxa, corrija o lançamento depois.` }
            }
            isSame={false}
            onSame={() => {
              isSame.current = true;
              submit();
            }}
            onOther={() => {
              otherIncome.current = question.income.id;
              submit();
            }}
          />
        )}
        <div className="space-y-1 text-sm">
          <p className="text-lg font-semibold">
            <Money cents={fee.amount} />
          </p>
          <p className="text-muted-foreground">O valor vem da locação. Se estiver errado, corrija o mês em Aluguéis do mês.</p>
        </div>
        <BookPicker
          books={knownBooks}
          book={book}
          onChange={(next) => {
            otherIncome.current = undefined;
            setQuestion(undefined);
            setBook(knownBooks.find(({ id }) => id === next) ?? book);
            form.setValue("category", "");
            form.setValue("account", "");
            form.setValue("book", next, { shouldDirty: true });
          }}
        />
        {catalog.isPending && (
          <BlockSkeleton>
            <Skeleton className="h-16 w-full" />
          </BlockSkeleton>
        )}
        {income?.length === 0 && <NoCategories group="income" />}
        {income && income.length > 0 && (
          <SelectField form={form} name="category" label="Categoria">
            <NativeSelectOption value="">Escolha uma categoria</NativeSelectOption>
            <CategoryChoices categories={income} groups={["income"]} />
          </SelectField>
        )}
        {!catalog.isPending && !catalog.data && <CategoriesFailure control={form.control} query={catalog} />}
        <Controller
          control={form.control}
          name="date"
          render={({ field, fieldState }) => (
            <DateField
              {...field}
              label="Data"
              help="O dia em que o dinheiro ficou com você."
              error={fieldState.error?.message}
            />
          )}
        />
        {catalog.data && catalog.data.accounts.length > 0 && (
          <SelectField
            form={form}
            name="account"
            label="Conta (opcional)"
            options={optionsOf(catalog.data.accounts)}
            emptyLabel="Sem conta"
          />
        )}
        <p className="text-sm wrap-anywhere">Cria 1 receita efetivada no livro {book.name}.</p>
      </RecordForm>
    </div>
  );
}
