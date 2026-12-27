"use client";

import Link from "next/link";
import { useFinanceAddress } from "@/features/finance/shared/components/use-finance-address";
import type { OpeningBalance } from "../api/use-reports";

export function OpeningBalanceNote({ balance: { source, year } }: { balance: OpeningBalance }) {
  const { href } = useFinanceAddress();
  const texts = {
    typed: "Informado por você.",
    carried: `Veio do saldo de dezembro de ${year - 1}.`,
    zero: "Sem saldo anterior: a conta parte de zero.",
  };
  return (
    <span className="text-sm font-normal whitespace-normal text-muted-foreground">
      {texts[source]}{" "}
      <Link
        href={href("/financeiro/ajustes", { secao: "saldo-inicial" })}
        className="inline-flex min-h-6 items-center text-primary underline underline-offset-4"
      >
        Alterar{" "}<span className="sr-only">saldo inicial de {year}</span>
      </Link>
    </span>
  );
}
