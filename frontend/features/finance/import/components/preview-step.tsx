"use client";

import { useEffect, useEffectEvent, useId, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { ChevronDown, SearchX, TriangleAlert } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { Pagination } from "@/components/shared/pagination";
import { RadioField } from "@/components/shared/radio-field";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import type { Book } from "../../shared/api/use-books";
import type { Category } from "../../shared/api/use-catalog";
import { BlockSkeleton } from "../../shared/components/finance-block";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { RowsSkeleton } from "../../shared/components/rows";
import { importQuery, type StatementImport } from "../api/imports";
import {
  counted,
  askedFilter,
  fitsFilter,
  formatCount,
  heldText,
  importedDays,
  linesPerPage,
  rowsOf,
  situationFilters,
  summaryOf,
  withAnswer,
  withCategory,
  withOther,
  withTicks,
} from "../lines";
import { CategorySheet } from "./category-sheet";
import { ConfirmBar } from "./confirm-bar";
import { LineList } from "./line-list";
import { StepHeading } from "./step-heading";
import type { ImportFlow } from "./use-import-flow";

type Props = { book: Book; id: string; categories: Category[]; flow: ImportFlow; headingRef: HeadingRef };

export function PreviewStep(props: Props) {
  const { book, id, flow, headingRef } = props;
  const query = useQuery(importQuery(book.id, id));
  const gone = query.error instanceof ApiError && query.error.status === 404 && !flow.confirming.includes(id);
  const expire = useEffectEvent(flow.expire);
  useEffect(() => {
    if (gone) expire();
  }, [gone]);

  return (
    <div className="space-y-6" aria-busy={query.isPending}>
      <StepHeading name="Conferência" steps={query.data?.format === "ofx" ? 3 : 4} headingRef={headingRef}>
        Confira o que vai entrar
      </StepHeading>
      {query.isPending && (
        <BlockSkeleton>
          <RowsSkeleton />
        </BlockSkeleton>
      )}
      {query.isLoadingError && !gone && (
        <ErrorState
          description="Não foi possível carregar as linhas do arquivo."
          retrying={query.isFetching}
          onRetry={() => {
            headingRef.current?.focus();
            void query.refetch();
          }}
        />
      )}
      {query.data && !gone && <Preview {...props} preview={query.data} />}
    </div>
  );
}

function Preview({ book, preview, categories, flow, headingRef }: Props & { preview: StatementImport }) {
  const id = useId();
  const listRef = useRef<HTMLHeadingElement>(null);
  const [asked, setAsked] = useState(false);
  const [defined, setDefined] = useState("");
  const { choices, picked } = flow;
  const { lines } = preview;
  const rows = useMemo(() => rowsOf(lines, choices, categories), [lines, choices, categories]);
  const summary = useMemo(() => summaryOf(rows), [rows]);
  const pending = flow.confirming.includes(preview.id);

  const countOf = (value: string) => {
    const wanted = situationFilters.find((option) => option.value === value)!;
    return lines.filter((line) => fitsFilter(line, wanted)).length;
  };
  const awaited = countOf(askedFilter);
  const similar = countOf("repetidas");
  const filters = situationFilters.filter(({ value }) => value !== askedFilter || awaited > 0);
  const known = filters.find(({ value }) => value === flow.filter);
  const special = picked && picked.filter === flow.filter ? picked : undefined;
  const filter = special?.filter ?? known?.value ?? "todas";
  const filtered = rows.filter(({ line }) =>
    special ? special.numbers.has(line.number) : !known || fitsFilter(line, known),
  );
  // After a refused commission, one touch would tick its line as new money.
  const selectable = special?.isRefused ? [] : filtered.filter((row) => row.selectable && !row.asks && !row.other);
  const pages = Math.max(1, Math.ceil(filtered.length / linesPerPage));
  const page = Math.min(flow.page, pages);
  const canImport = rows.some((row) => row.selectable);
  const days = useMemo(() => importedDays(lines), [lines]);
  const held = rows.filter((row) => row.held).length;
  const othersAreTicked = held < countOf("novas");
  // Only the switch of the account: nothing here looks at any rental.
  const hasRentalMonths = useCurrentUser().data?.rental_months_enabled === true;

  const hasCommissions = book.kind === "business";

  const change = (next: Parameters<typeof flow.changeChoices>[0]) => {
    setDefined("");
    flow.changeChoices(next);
  };
  const focusList = () =>
    setTimeout(() => {
      listRef.current?.focus({ preventScroll: true });
      listRef.current?.parentElement?.scrollIntoView?.();
    });
  const openPage = (next: number) => {
    flow.goTo(next);
    focusList();
  };

  return (
    <>
      {flow.changed && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{flow.changed}</FormAlert>
        </div>
      )}
      <fieldset
        disabled={pending}
        className="min-w-0 space-y-6 [@media(min-height:600px)]:[&_:is(a,button,input,select)]:scroll-mb-64 md:[@media(min-height:600px)]:[&_:is(a,button,input,select)]:scroll-mb-44"
      >
        {canImport ? (
          <Alert role="note">
            <TriangleAlert className="text-warning!" aria-hidden />
            <AlertTitle>Deixe de fora o que contaria duas vezes</AlertTitle>
            <AlertDescription>
              {flow.isReopened && (
                <p className="mb-1 leading-5!">
                  Se você já tinha começado a conferir, as escolhas não ficaram guardadas. Confira de novo antes de importar.
                </p>
              )}
              {days && held > 0 && <p className="mb-1 leading-5!">{heldText(held, days)}</p>}
              <p className="leading-5!">
                {held === 0 && "As Novas começam marcadas. Entre elas"}
                {held > 0 && (othersAreTicked ? "As outras Novas começam marcadas. Entre elas" : "Entre as Novas")} pode haver
                um valor que você já lançou, o pagamento da fatura do cartão, um movimento entre as suas contas ou um
                resgate com o rendimento junto.
              </p>
              {hasCommissions && (
                <p className="mt-1 leading-5!">
                  Comissão que caiu com outro valor também vem como Nova: na própria linha, toque em “É uma comissão, com
                  outro valor”.
                </p>
              )}
              {hasRentalMonths && (
                <p className="mt-1 leading-5!">
                  Desmarque os aluguéis de imóveis de outras pessoas e os repasses aos proprietários: esse dinheiro não é
                  seu.
                </p>
              )}
              {awaited > 0 && (
                <p className="mt-1 leading-5!">
                  {awaited === 1
                    ? "Uma linha pode ser um valor que já está no livro como Aguardando e começa de fora. Escolha o que fazer na própria linha, marcada com Confira."
                    : `${formatCount(awaited)} linhas podem ser valores que já estão no livro como Aguardando e começam de fora. Escolha o que fazer em cada linha marcada com Confira.`}{" "}
                  <Button
                    type="button"
                    variant="link"
                    className="h-auto min-h-11 px-0 md:min-h-6"
                    onClick={() => {
                      flow.show(askedFilter);
                      focusList();
                    }}
                  >
                    Mostrar só Confira
                  </Button>
                </p>
              )}
              {similar > 0 && (
                <p className="mt-1 leading-5!">
                  {similar === 1 ? "Uma linha parece repetida" : `${formatCount(similar)} linhas parecem repetidas`} e
                  {similar === 1 ? " começa desmarcada" : " começam desmarcadas"}. A marca pode errar. Se o
                  lançamento do livro ainda está Aguardando, veja abaixo.
                </p>
              )}
            </AlertDescription>
            <details className="group col-start-2 max-w-prose text-muted-foreground">
              <summary className="flex min-h-11 w-fit cursor-pointer list-none items-center gap-1 rounded-md font-semibold text-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring md:min-h-9 [&::-webkit-details-marker]:hidden">
                Ver o que deixar de fora
                <ChevronDown aria-hidden className="size-4 group-open:rotate-180" />
              </summary>
              <ul className="list-disc space-y-1 pl-4">
                <li>
                  Valores que já estão no livro como Aguardando. Em Lançamentos, toque em Marcar como efetivado no que já
                  está lá. Se a linha está marcada com Confira, responda nela.
                  {/* Marcar como efetivado asks only for the date. */}
                  <p className="leading-5!">
                    {hasCommissions ? "Se não é comissão e o valor caiu diferente" : "Se o valor caiu diferente (imposto, divisão)"}, abra
                    o lançamento, corrija o valor e a data e mude para Efetivado. Se duas parcelas caíram juntas, deixe a
                    linha de fora e marque cada uma.
                  </p>
                </li>
                <li>
                  Pagamento de fatura, se as compras do cartão já estão no livro: registre em Cartões. Se não estão, importe
                  a linha como Gasto.
                </li>
                <li>Movimentos entre contas do mesmo livro.</li>
                {hasRentalMonths && (
                  <li>
                    Desses aluguéis, entram no livro só a sua taxa e a comissão da locação. Se a taxa foi descontada do
                    aluguel, ela não tem linha própria no extrato: lance à mão.
                  </li>
                )}
              </ul>
              <p className="mt-1 leading-5!">
                Deixe de fora também os resgates que vieram com o rendimento na mesma linha. Lance à mão: o valor investido
                como Resgate e o que rendeu como Receita. Se enviar este arquivo de novo, deixe a linha de fora outra vez.
              </p>
            </details>
          </Alert>
        ) : (
          <Alert role="note">
            <AlertDescription className="text-foreground">
              {countOf("ja-importadas") === lines.length
                ? "Tudo deste arquivo já está no livro."
                : "Nenhuma linha deste arquivo pode ser importada."}
            </AlertDescription>
          </Alert>
        )}
        <p className="text-sm wrap-anywhere">
          Conta bancária: <span className="font-semibold">{preview.account.name}</span>.
          {canImport && " As linhas selecionadas entram como Efetivado."}
        </p>
        <RadioField
          legend="Mostrar"
          value={filter}
          onValueChange={flow.show}
          className="grid-cols-1 gap-x-6 gap-y-0 min-[480px]:grid-cols-2 md:flex md:flex-wrap"
          options={[
            ...filters.map(({ value, label }) => ({ value, label: `${label} ${formatCount(countOf(value))}` })),
            ...(picked ? [{ value: picked.filter, label: `${picked.label} ${formatCount(picked.numbers.size)}` }] : []),
          ]}
        />
        {rows.filter((row) => row.selectable).length > 1 && (
          <p className="text-sm">
            Escolha a categoria das linhas diferentes. Para as outras, toque em Definir categoria: ela preenche de uma vez
            as selecionadas que estão sem.
          </p>
        )}
        {canImport && (
          <div className="flex flex-col gap-2 md:flex-row md:items-center md:justify-between">
            {selectable.length > 0 && (
              <div className="flex items-center gap-3 px-4">
                <Checkbox
                  id={`${id}-all`}
                  checked={selectable.every(({ ticked }) => ticked)}
                  onCheckedChange={(checked) => change((last) => withTicks(last, selectable, checked === true))}
                />
                <Label htmlFor={`${id}-all`} className="min-h-11 font-normal">
                  {selectable.length === 1
                    ? "Selecionar a linha deste filtro"
                    : `Selecionar as ${formatCount(selectable.length)} linhas deste filtro`}
                </Label>
              </div>
            )}
            <div className="flex flex-col gap-2 md:ml-auto md:flex-row md:items-center md:gap-3">
              <p role="status" className="text-sm empty:sr-only max-md:order-last">
                {defined}
              </p>
              <CategorySheet
                ticked={summary.imported}
                categories={categories}
                onChange={change}
                onDefined={setDefined}
                headingRef={headingRef}
              />
            </div>
          </div>
        )}
        <section className="space-y-4">
          <h3 ref={listRef} tabIndex={-1} className="sr-only">
            Linhas do arquivo
          </h3>
          {canImport && filtered.length > 0 && (
            <a
              href={`#${id}-import`}
              className="sr-only rounded-md bg-background px-3 py-2 text-sm focus:not-sr-only"
              onClick={(event) => {
                event.preventDefault();
                document.getElementById(`${id}-import`)?.focus();
              }}
            >
              Pular para Importar ({counted(summary.ticked.length, "linha marcada", "linhas marcadas")})
            </a>
          )}
          {filtered.length === 0 ? (
            <EmptyState icon={SearchX} title="Nenhuma linha neste filtro" description="Escolha outra opção em Mostrar." />
          ) : (
            <LineList
              rows={filtered.slice((page - 1) * linesPerPage, page * linesPerPage)}
              account={preview.account.name}
              awaited={hasCommissions ? { bookId: book.id, account: preview.account, settled: summary.settled, headingRef } : undefined}
              categories={categories}
              caption={`Linhas do arquivo, página ${page} de ${pages}`}
              pointsMissing={asked}
              onTick={(row, ticked) => change((last) => withTicks(last, [row], ticked))}
              onAnswer={(row, answer) => change((last) => withAnswer(last, row, answer))}
              onOther={(row, commission) => change((last) => withOther(last, row, commission))}
              onCategory={(row, category) => change((last) => withCategory(last, [row], category))}
            />
          )}
          {pages > 1 && (
            <Pagination page={page} totalPages={pages} total={filtered.length} onPageChange={openPage} />
          )}
        </section>
        <Button type="button" variant="outline" className="h-11 max-md:w-full md:h-9" onClick={flow.backFromPreview}>
          Voltar
        </Button>
      </fieldset>
      {canImport && (
        <ConfirmBar
          buttonId={`${id}-import`}
          summary={summary}
          asked={asked}
          failure={flow.failure}
          pending={pending}
          onConfirm={() => {
            const ready = summary.ticked.length > 0 && summary.missing.length === 0 && summary.twice.length === 0;
            setAsked(!ready);
            if (ready) void flow.confirm(preview, summary.ticked, categories);
          }}
          onShowMissing={() => {
            flow.pick({
              filter: "sem-categoria",
              label: "Sem categoria",
              numbers: new Set(summary.missing.map(({ line }) => line.number)),
            });
            focusList();
          }}
          onShowTwice={() => {
            flow.pick({
              filter: "mesma-comissao",
              label: summary.areCommissions ? "Mesma comissão" : "Mesmo lançamento",
              numbers: new Set(summary.twice.map(({ line }) => line.number)),
            });
            focusList();
          }}
          onShowSimilar={() => {
            flow.show("repetidas");
            focusList();
          }}
        />
      )}
    </>
  );
}
