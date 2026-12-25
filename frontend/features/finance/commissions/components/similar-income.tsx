import Link from "next/link";
import { useState } from "react";
import { focusOnMount } from "@/components/shared/failure-text";
import { formatMoney } from "@/components/shared/money";
import { Button } from "@/components/ui/button";
import type { Book } from "../../shared/api/use-books";
import { entryGroups } from "../../shared/amounts";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { shownDate } from "../../shared/periods";
import type { SimilarIncome } from "../api/commissions";

// Two equal incomes may both be real, so only the person knows. Nothing was saved when this shows.
export function SimilarIncomeQuestion({
  income: { amount, count, date, description },
  book,
  onOther,
}: {
  income: SimilarIncome;
  book: Book;
  onOther: () => void;
}) {
  const { href } = useFinanceAddress();
  const [isSame, setSame] = useState(false);
  const [year, month] = date.split("-");
  const title = isSame ? "Para não contar duas vezes" : "Este dinheiro já está no livro?";
  return (
    <div
      key={title}
      ref={focusOnMount}
      data-slot="save-failure"
      tabIndex={-1}
      role="group"
      aria-label={title}
      className="space-y-3 rounded-lg border p-4 text-sm wrap-anywhere"
    >
      <p className="font-semibold">{title}</p>
      <p>
        {count > 1
          ? `O livro ${book.name} já tem ${count} receitas parecidas. A mais próxima: `
          : `O livro ${book.name} já tem uma receita parecida: `}
        {description}, R$&nbsp;{formatMoney(amount)}, em {shownDate(date)}.
      </p>
      {isSame ? (
        <>
          <ol className="list-decimal space-y-1 pl-5">
            <li>Em Lançamentos, exclua esta receita.</li>
            <li>Volte aqui e confirme a comissão.</li>
            <li>Marque a parcela como Efetivado, com a data em que o dinheiro entrou: {shownDate(date)}.</li>
          </ol>
          <Link
            href={href("/financeiro/lancamentos", {
              livro: book.id,
              ano: year,
              mes: String(Number(month)),
              grupo: entryGroups.income.slug,
            })}
            className="inline-flex min-h-11 items-center text-primary underline underline-offset-4 md:min-h-6"
          >
            Ver receitas do mês
          </Link>
        </>
      ) : (
        <>
          <p>A comissão ainda não foi confirmada. Se for o mesmo dinheiro, ele contaria duas vezes.</p>
          <div className="flex flex-col gap-2">
            <Button type="button" variant="outline" className="h-11 w-full" onClick={() => setSame(true)}>
              É esta comissão
            </Button>
            <Button type="button" variant="outline" className="h-11 w-full" onClick={onOther}>
              É outro dinheiro
            </Button>
          </div>
        </>
      )}
    </div>
  );
}
