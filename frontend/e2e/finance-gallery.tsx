"use client";

import { useEffect, useState } from "react";
import { useSearchParams } from "next/navigation";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Meter } from "@/components/shared/meter";
import { Money } from "@/components/shared/money-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { entryGroups, formatShare } from "@/features/finance/shared/amounts";
import { booksKey, financeKey, type Book } from "@/features/finance/shared/api/use-books";
import { allBooks, chargeCountKey, commissionCountKey } from "@/features/finance/shared/api/use-counts";
import { FinanceBlock, keepWithinBook } from "@/features/finance/shared/components/finance-block";
import { FinancePage } from "@/features/finance/shared/components/finance-page";
import { MonthlyChart } from "@/features/finance/shared/components/monthly-chart";
import { totalsHelp } from "@/features/finance/shared/messages";
import type { Period } from "@/features/finance/shared/periods";
import {
  budgetStatuses,
  chargeStatuses,
  entryStatuses,
  invoiceStatuses,
} from "@/features/finance/shared/statuses";

const books: Book[] = [
  { id: "empresa", name: "Empresa Exemplo", kind: "business" },
  { id: "pessoal", name: "Pessoal", kind: "personal" },
];

const rows = Array.from({ length: 12 }, (_, index) => ({
  month: index + 1,
  income: { total: 800_000 + index * 95_000, settled: 700_000 + index * 60_000 },
  expense: { total: 620_000 + (index % 4) * 130_000, settled: 600_000 },
  accumulated: { total: -250_000 + index * 110_000, settled: -250_000 + index * 70_000 },
}));

const statuses = [entryStatuses, invoiceStatuses, chargeStatuses, budgetStatuses];

export function FinanceGallery() {
  const client = useQueryClient();
  const noBooks = useSearchParams().get("cenario") === "sem-livros";

  useEffect(() => {
    client.setQueryData(booksKey, noBooks ? [] : books);
    client.setQueryData(chargeCountKey(allBooks), 4);
    client.setQueryData(chargeCountKey("empresa"), 3);
    client.setQueryData(chargeCountKey("pessoal"), 1);
    client.setQueryData(commissionCountKey, 1);
  }, [client, noBooks]);

  return (
    <FinancePage
      title="Componentes"
      period="month-or-year"
      actions={<Button className="h-11 md:h-9">Novo lançamento</Button>}
      skeleton={<Skeleton className="h-40 w-full" />}
    >
      {(context) => <Content {...context} />}
    </FinancePage>
  );
}

function Content({ book, period }: { book: Book; period: Period }) {
  const [failing, setFailing] = useState(false);
  const query = useQuery({
    queryKey: [...financeKey(book.id), "sample", period, failing],
    queryFn: async () => {
      await new Promise((resolve) => setTimeout(resolve, 300));
      if (failing) throw new Error("sample");
      return period.year * 100;
    },
    retry: false,
    placeholderData: keepWithinBook(book.id),
  });
  return (
    <div className="space-y-6">
      <FinanceBlock
        query={query}
        errorText="Não foi possível carregar o resumo."
        skeleton={<Skeleton className="h-10 w-full" />}
      >
        {(cents) => (
          <p>
            Resultado de {book.name}: <Money cents={cents} />
          </p>
        )}
      </FinanceBlock>
      <Button variant="outline" className="h-11 md:h-9" onClick={() => setFailing(true)}>
        Simular falha
      </Button>
      <p className="text-sm text-muted-foreground">{totalsHelp}</p>
      <ul>
        {Object.values(entryGroups).map(({ label, sign, icon: Icon }) => (
          <li key={label} className="flex items-center gap-2 border-b py-2">
            <Icon className="size-4" aria-hidden />
            <span className="flex-1">{label}</span>
            <Money cents={123_456} sign={sign} />
          </li>
        ))}
        <li className="flex justify-between py-2 font-semibold">
          Saldo do mês
          <Money cents={-123_456} />
        </li>
      </ul>
      <div className="flex flex-wrap gap-2">
        {statuses.flatMap((group) =>
          Object.entries(group).map(([name, status]) => <StatusBadge key={name} status={status} />),
        )}
      </div>
      {[79_960, 90_000, 120_000].map((used, index) => (
        <div key={used} className="space-y-1">
          <p className="text-sm">
            {formatShare(used, 100_000)}, <Money cents={used} /> de <Money cents={100_000} />
          </p>
          <Meter value={used} max={100_000} tone={(["primary", "warning", "destructive"] as const)[index]} />
        </div>
      ))}
      <MonthlyChart
        form="bars"
        title="Receitas e gastos por mês"
        fact="Receitas e gastos por mês em 2026. A maior receita foi em dezembro, R$ 18.450,00."
        year={2026}
        series={["income", "expense"]}
        rows={rows}
        openMonth={12}
      />
      <MonthlyChart
        form="line"
        title="Saldo acumulado em 2026"
        fact="Saldo acumulado em 2026. Começou o ano em menos R$ 2.500,00 e terminou em R$ 9.600,00."
        year={2026}
        series={["accumulated"]}
        rows={rows}
      />
    </div>
  );
}
