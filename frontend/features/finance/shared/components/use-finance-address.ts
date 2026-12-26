import { parseAsString, useQueryStates } from "nuqs";
import { useOwnAddress } from "@/components/shared/use-own-address";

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
  lancamento: parseAsString,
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
  lancamento: null,
  pagina: null,
};

export function useFinanceAddress() {
  const [address, setAddress] = useQueryStates(parsers);
  const { livro, pessoal, ano, mes, pagina } = useOwnAddress(address);

  const href = (path: string, params: Record<string, string | null> = {}) => {
    const search = new URLSearchParams();
    for (const [name, value] of Object.entries({ livro, ano, mes, ...params })) {
      if (value) search.set(name, value);
    }
    return search.size > 0 ? `${path}?${search}` : path;
  };

  // By the id: the entry keeps the name that its charge or loan had on the day.
  const entryAt = (bookId: string, date: string, entryId: string) => {
    const [year, month] = date.split("-");
    return href("/financeiro/lancamentos", { livro: bookId, ano: year, mes: String(Number(month)), lancamento: entryId });
  };

  const openBook = (id: string | null) => void setAddress({ ...withoutBookFilters, livro: id }, { history: "push" });

  return { livro, pessoal, ano, mes, pagina, setAddress, openBook, href, entryAt };
}
