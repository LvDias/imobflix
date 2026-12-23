import Link from "next/link";
import { entryGroups, type EntryGroup } from "../amounts";
import { useFinanceAddress } from "./use-finance-address";

export function NoCategories({ group }: { group: EntryGroup }) {
  const { href } = useFinanceAddress();
  return (
    <p className="text-sm">
      Este livro ainda não tem categorias de {entryGroups[group].label}.{" "}
      <Link href={href("/financeiro/ajustes", { secao: "categorias" })} className="text-primary underline">
        Cadastrar em Ajustes
      </Link>
    </p>
  );
}
