import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { parseAsString, useQueryStates } from "nuqs";
import { toast } from "sonner";
import { z } from "zod";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { ApiError } from "@/lib/api/client";
import { financeKey, type Book } from "../../shared/api/use-books";
import { useCatalog, type Category } from "../../shared/api/use-catalog";
import {
  confirmStatement,
  importQuery,
  type ColumnsQuery,
  type StatementColumns,
  type StatementImport,
  type StatementLine,
} from "../api/imports";
import { areCommissions, changedNumbers, counted, doneText, noChoices, settledBy, withTicks, type Choices, type ImportRow } from "../lines";
import { suggestedColumns, type ColumnValues } from "../schemas/import";

type Sent = { file: File; account: string; table?: StatementColumns };
export type Picked = { filter: "sem-categoria" | "mesma-comissao" | "mudaram"; label: string; numbers: ReadonlySet<number>; isRefused?: boolean };
export type ImportResult = {
  id: string;
  account: string;
  steps: number;
  entries: number;
  settled: number;
  // Nothing else was settled.
  areCommissions: boolean;
  // What each settled entry was planned for: the date in the book is now the one of the statement.
  planned: { description: string; date: string }[];
  // The installments that took another amount: going back to Aguardando does not bring the expected one back.
  otherAmounts: { entry_id: string; description: string; expected_amount: number; amount: number }[];
  newestOn: string;
  alreadyImported: number;
  withError: number;
  notSelected: number;
  betweenBooks: boolean;
  // The entries still Aguardando whose lines stayed out.
  awaited: NonNullable<StatementLine["similar"]>[];
};
type State = {
  sent?: Sent;
  inColumns: boolean;
  columns?: ColumnValues;
  preview?: { id: string; columns?: string };
  choices: Choices & { id?: string };
  picked?: Picked;
  confirming: string[];
  failure?: string;
  changed?: string;
  notice?: string;
  result?: ImportResult;
};

const start: State = { inColumns: false, confirming: [], choices: noChoices };
const expired = "Esta prévia não está mais disponível. Envie o arquivo de novo.";
const accountGone =
  "A conta bancária desta prévia foi excluída, e nada foi importado. Escolha outra conta e envie o arquivo de novo.";

const situationsChanged = (count: number) =>
  count === 0
    ? "O livro mudou durante a importação, e nada foi importado. Confira e importe de novo."
    : `${counted(count, "linha mudou", "linhas mudaram")} de situação. Confira e importe de novo.`;

const failureAway = (error: unknown) =>
  error instanceof ApiError && error.status < 500
    ? "O extrato não foi importado. Abra a importação e confira de novo."
    : "Não sabemos se o extrato foi importado. Confira os lançamentos antes de enviar de novo.";

export function useImportFlow(book: Book) {
  const client = useQueryClient();
  const catalog = useCatalog(book.id);
  const [address, setAddress] = useQueryStates({ importacao: parseAsString, situacao: parseAsString, pagina: parseAsString });
  const [state, setState] = useState(start);
  const shown = useRef<string>(null);
  const sending = useRef(new Set<string>());
  // Sent before without an answer. The next answer may be of that first request, with other choices.
  const unanswered = useRef(new Set<string>());

  const id = z.guid().safeParse(address.importacao).success ? address.importacao : null;
  const { sent, result } = state;
  const choices = state.choices.id === id ? state.choices : noChoices;
  const step = result && (id === null || id === result.id) ? "result" : id ? "preview" : state.inColumns ? "columns" : "file";

  useEffect(() => {
    shown.current = id;
    return () => {
      shown.current = null;
    };
  }, [id]);
  useEffect(() => () => setState(({ confirming }) => ({ ...start, confirming })), []);

  const change = (next: Partial<State>) => setState((last) => ({ ...last, ...next }));
  const openPreview = (next: string | null, history: "push" | "replace" = "push") =>
    void setAddress({ importacao: next, situacao: null, pagina: null }, { history });
  const show = (filter: string | null) => void setAddress({ situacao: filter, pagina: null });
  const changeChoices = (next: (last: Choices) => Choices) =>
    setState((last) => ({
      ...last,
      failure: undefined,
      choices: { ...next(last.choices.id === id ? last.choices : noChoices), id: id ?? undefined },
    }));

  const drop = (notice: string) => {
    change({ notice, inColumns: false, preview: undefined, choices: noChoices, picked: undefined, failure: undefined, changed: undefined });
    openPreview(null, "replace");
  };

  const openSaved = (preview: StatementImport, next: Partial<State>, columns?: ColumnsQuery) => {
    client.setQueryData(importQuery(book.id, preview.id).queryKey, preview);
    change({
      ...next,
      preview: { id: preview.id, columns: columns && JSON.stringify(columns) },
      choices: noChoices,
      picked: undefined,
      failure: undefined,
      changed: undefined,
      notice: undefined,
    });
    openPreview(preview.id);
  };

  const settle = async (preview: StatementImport, rows: ImportRow[], failure: unknown) => {
    const query = importQuery(book.id, preview.id);
    if (!(failure instanceof ApiError) || failure.status >= 500) unanswered.current.add(preview.id);
    if (shown.current !== preview.id) {
      toast.error(failureAway(failure));
      return client.invalidateQueries({ queryKey: query.queryKey });
    }
    if (!(failure instanceof Error)) return;
    if (isUnconfirmed(failure)) {
      // The name of the button. Sending the file again would be another import, that nothing ties to this one.
      const button = rows.every((row) => settledBy(row)) ? "Efetivar" : "Importar";
      const next = `toque de novo em ${button}, sem enviar o arquivo outra vez: nada entra duas vezes`;
      return change({ failure: maybeDone(failure, "o extrato foi importado", next) });
    }
    if (!(failure instanceof ApiError)) return change({ failure: failureText(failure) });
    if (failure.status === 404) return drop(expired);
    if (failure.status === 422) {
      if (failure.detail?.field === "account") {
        void catalog.refetch();
        return drop(accountGone);
      }
      const position = /^lines\[(\d+)\]\.category$/.exec(failure.detail?.field ?? "")?.[1];
      const refused = position && rows[Number(position)]?.category;
      if (refused) {
        const name = catalog.data?.categories.find((category) => category.id === refused)?.name;
        await catalog.refetch();
        if (shown.current !== preview.id) return;
        return setState((last) => ({
          ...last,
          choices: { ...last.choices, categories: new Map([...last.choices.categories].filter(([, category]) => category !== refused)) },
          failure: `A categoria ${name ?? "escolhida"} não pode mais ser usada nestas linhas. Escolha outra.`,
        }));
      }
    }
    // Which one changed is not said: all are chosen again. Out, and not back to how they came: a new line would go in as
    // money that is already in the book.
    const isChanged = failure.detail?.code === "commission_changed";
    const refusedLine = /^lines\[(\d+)\]\.settles_with_other_amount$/.exec(failure.detail?.field ?? "")?.[1];
    const again = rows.filter((row, index) => row.other && (isChanged || index === Number(refusedLine)));
    if (again.length > 0) {
      setState((last) => ({ ...last, choices: { ...last.choices, ...withTicks(last.choices, again, false) } }));
      void client.invalidateQueries({ queryKey: [...financeKey(book.id), "entries"] });
    }
    if (failure.status !== 409 && again.length === 0) return change({ failure: failureText(failure) });
    // The person sent them ticked: lines that went in meanwhile must not untick the others around them.
    const kept = rows.filter(({ settles }) => !settles);
    setState((last) => ({ ...last, choices: { ...last.choices, ...withTicks(last.choices, kept, true) } }));
    try {
      const { lines } = await client.fetchQuery({ ...query, staleTime: 0 });
      if (shown.current !== preview.id) return;
      const changed = changedNumbers(preview.lines, lines);
      const numbers = new Set([...changed, ...again.map(({ line }) => line.number)]);
      change({
        changed: again.length > 0 ? failure.detail?.message : situationsChanged(changed.length),
        picked: numbers.size > 0 ? { filter: "mudaram", label: "Mudaram", numbers, isRefused: again.length > 0 } : undefined,
      });
      show(numbers.size > 0 ? "mudaram" : null);
    } catch (reading) {
      if (shown.current !== preview.id) return;
      if (reading instanceof ApiError && reading.status === 404) drop(expired);
      else change({ failure: again.length > 0 || failure.detail?.code === "refused" ? failure.detail?.message : situationsChanged(0) });
    }
  };

  const confirm = async (preview: StatementImport, rows: ImportRow[], categories: Category[]) => {
    if (sending.current.has(preview.id)) return;
    sending.current.add(preview.id);
    setState((last) => ({
      ...last,
      confirming: [...last.confirming, preview.id],
      failure: undefined,
      changed: undefined,
    }));
    try {
      const { entries, settled_entries: settled, newest_on, other_amounts: otherAmounts } = await confirmStatement(
        book.id,
        preview.id,
        rows.map(({ line: { number, situation, similar }, settles, other, category }) => {
          if (other) return { number, situation, settles_with_other_amount: { entry_id: other.id, expected_amount: other.amount } };
          return settles ? { number, situation, settles_entry_id: similar?.id } : { number, situation, category };
        }),
      );
      const settledEntries = rows.flatMap((row) => settledBy(row) ?? []);
      const ofCommissions = areCommissions(rows.filter(({ settles }) => settles));
      const isSettled = ({ similar }: StatementLine) => settledEntries.some(({ id }) => id === similar?.id);
      const count = (situation: string) => preview.lines.filter((line) => line.situation === situation).length;
      const [alreadyImported, withError] = [count("already_imported"), count("error")];
      const groups = categories.filter(({ id }) => rows.some(({ category }) => category === id)).map(({ group }) => group);
      const stillShown = shown.current === preview.id;
      setState((last) => ({
        ...last,
        ...(last.choices.id === preview.id && { choices: noChoices }),
        ...(last.preview?.id === preview.id && { preview: undefined }),
        ...(stillShown && {
          sent: undefined,
          inColumns: false,
          columns: undefined,
          picked: undefined,
          result: {
            id: preview.id,
            account: preview.account.name,
            steps: preview.format === "csv" ? 4 : 3,
            entries,
            settled,
            areCommissions: ofCommissions,
            planned: unanswered.current.has(preview.id) ? [] : settledEntries,
            otherAmounts,
            newestOn: newest_on,
            alreadyImported,
            withError,
            notSelected: Math.max(0, preview.lines.length - entries - settled - alreadyImported - withError),
            awaited: preview.lines
              .filter((line) => !isSettled(line) && !rows.some((row) => row.line.number === line.number))
              .flatMap(({ similar }) => (similar?.can_settle ? [similar] : [])),
            betweenBooks: book.kind === "business" && groups.some((group) => group === "contribution" || group === "withdrawal"),
          },
        }),
      }));
      if (stillShown) openPreview(null, "replace");
      else toast.success(`${doneText(entries, settled, ofCommissions)} em ${preview.account.name}.`);
      client.removeQueries({ queryKey: importQuery(book.id, preview.id).queryKey });
      void client.invalidateQueries({ queryKey: ["finance"] });
    } catch (failure) {
      await settle(preview, rows, failure);
    } finally {
      sending.current.delete(preview.id);
      setState((last) => ({ ...last, confirming: last.confirming.filter((other) => other !== preview.id) }));
    }
  };

  return {
    ...state,
    id,
    step,
    choices,
    // By its address, and not by a file sent now: what was chosen in it before is lost.
    isReopened: id !== null && state.preview?.id !== id,
    dirty: step !== "result" && !state.confirming.includes(id ?? "") && state.choices.ticks.size + state.choices.categories.size > 0,
    filter: address.situacao,
    page: /^[1-9]\d{0,3}$/.test(address.pagina ?? "") ? Number(address.pagina) : 1,
    catalog,
    show,
    goTo: (page: number) => void setAddress({ pagina: page === 1 ? null : String(page) }, { history: "push" }),
    changeChoices,
    pick: (picked: Picked) => {
      change({ picked });
      show(picked.filter);
    },
    openSaved,
    openColumns: (next: Sent & { table: StatementColumns }) =>
      change({ sent: next, inColumns: true, columns: suggestedColumns(next.table), preview: undefined, notice: undefined }),
    reopen: (file: File, account: string) => {
      if (sent?.file !== file || sent.account !== account) return false;
      if (sent.table) change({ inColumns: true, notice: undefined });
      else if (state.preview) openPreview(state.preview.id);
      return Boolean(sent.table ?? state.preview);
    },
    reopenPreview: (columns: ColumnsQuery) => {
      if (!state.preview || state.preview.columns !== JSON.stringify(columns)) return false;
      openPreview(state.preview.id);
      return true;
    },
    keepColumns: (columns: ColumnValues) => change({ columns }),
    backToFile: () => change({ inColumns: false }),
    backFromPreview: () => {
      change({ inColumns: Boolean(sent?.table) });
      openPreview(null);
    },
    expire: () => drop(expired),
    confirm,
    restart: () => setState(({ confirming }) => ({ ...start, confirming })),
  };
}

export type ImportFlow = ReturnType<typeof useImportFlow>;
