import Link from "next/link";
import { useId } from "react";
import { focusOnMount } from "@/components/shared/failure-text";
import { formatMoney } from "@/components/shared/money";
import { Button } from "@/components/ui/button";
import type { Book } from "../../shared/api/use-books";
import { entryGroups } from "../../shared/amounts";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { shownDate } from "../../shared/periods";
import type { SimilarIncome } from "../api/commissions";

const ofCommission = {
  waits: "A comissão ainda não foi confirmada. Se for o mesmo dinheiro, ele contaria duas vezes.",
  same: "É esta comissão",
};

// Two equal incomes may both be real, so only the person knows. Nothing was saved when this shows.
export function SimilarIncomeQuestion({
  income: { amount, count, date, description, status },
  book,
  texts = ofCommission,
  isSame,
  onSame,
  onOther,
}: {
  income: SimilarIncome;
  book: Book;
  texts?: typeof ofCommission;
  isSame: boolean;
  onSame: (isSame: boolean) => void;
  onOther: () => void;
}) {
  const { href } = useFinanceAddress();
  const id = useId();
  const [year, month] = date.split("-");
  const isAwaited = status === "pending";
  const title = isSame ? "Para não contar duas vezes" : "Este dinheiro já está no livro?";
  return (
    <div
      key={title}
      ref={focusOnMount}
      data-slot="save-failure"
      tabIndex={-1}
      role="group"
      aria-label={title}
      aria-describedby={id}
      className="space-y-3 rounded-lg border p-4 text-sm wrap-anywhere"
    >
      <p className="font-semibold">{title}</p>
      <div id={id} className="space-y-3">
        <p>
          {count > 1
            ? `O livro ${book.name} já tem ${count} receitas parecidas. A mais próxima: `
            : `O livro ${book.name} já tem uma receita parecida: `}
          {description}, R$&nbsp;{formatMoney(amount)}, {isAwaited ? "aguardando, prevista para" : "em"} {shownDate(date)}.
        </p>
        {isSame ? (
          <ol className="list-decimal space-y-1 pl-5">
            {/* Not to remove it: the next statement would offer the line of an imported one again. */}
            <li>Em Lançamentos, mude a situação desta receita para Cancelado.</li>
            {isAwaited ? (
              <li>Volte aqui e confirme a comissão.</li>
            ) : (
              <>
                <li>
                  Volte aqui, ponha a data {shownDate(date)} na parcela que já entrou e confirme a comissão.
                </li>
                <li>Em Lançamentos, toque em Marcar como efetivado nessa parcela. Se usa contas, escolha a conta no lançamento.</li>
              </>
            )}
          </ol>
        ) : (
          <p>{texts.waits}</p>
        )}
      </div>
      {isSame && (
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
      )}
      <div className="flex flex-col gap-2">
        <Button type="button" variant="outline" className="h-11 w-full" onClick={() => onSame(!isSame)}>
          {isSame ? "Voltar à pergunta" : texts.same}
        </Button>
        {!isSame && (
          <Button type="button" variant="outline" className="h-11 w-full" onClick={onOther}>
            É outro dinheiro
          </Button>
        )}
      </div>
    </div>
  );
}
