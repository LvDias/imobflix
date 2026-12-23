import { parseAsString, useQueryStates } from "nuqs";

const parsers = {
  livro: parseAsString,
  pessoal: parseAsString,
  ano: parseAsString,
  mes: parseAsString,
  categoria: parseAsString,
  subcategoria: parseAsString,
  origem: parseAsString,
  cartao: parseAsString,
  fatura: parseAsString,
  importacao: parseAsString,
  comissao: parseAsString,
  pagina: parseAsString,
};

const withoutBookFilters = {
  pessoal: null,
  categoria: null,
  subcategoria: null,
  origem: null,
  cartao: null,
  fatura: null,
  importacao: null,
  comissao: null,
  pagina: null,
};

export function useFinanceAddress() {
  const [{ livro, pessoal, ano, mes, pagina }, setAddress] = useQueryStates(parsers);

  const href = (path: string, params: Record<string, string | null> = {}) => {
    const search = new URLSearchParams();
    for (const [name, value] of Object.entries({ livro, ano, mes, ...params })) {
      if (value) search.set(name, value);
    }
    return search.size > 0 ? `${path}?${search}` : path;
  };

  const entriesOf = (bookId: string, date: string, search: string) => {
    const [year, month] = date.split("-");
    return href("/financeiro/lancamentos", { livro: bookId, ano: year, mes: String(Number(month)), busca: search });
  };

  const openBook = (id: string | null) => void setAddress({ ...withoutBookFilters, livro: id }, { history: "push" });

  return { livro, pessoal, ano, mes, pagina, setAddress, openBook, href, entriesOf };
}
