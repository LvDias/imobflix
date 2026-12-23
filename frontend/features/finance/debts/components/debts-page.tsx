"use client";

import { Money } from "@/components/shared/money-text";
import { Skeleton } from "@/components/ui/skeleton";
import { BlockSkeleton, showsOnlyError } from "../../shared/components/finance-block";
import { FinancePage } from "../../shared/components/finance-page";
import { useCardDebts, useLoans } from "../api/debts";
import { CardDebts, DebtRowsSkeleton } from "./card-debts";
import { Loans } from "./loans";

export function DebtsPage() {
  return (
    <FinancePage
      title="Dívidas"
      skeleton={
        <div className="space-y-8">
          <TotalSkeleton />
          <DebtRowsSkeleton />
          <DebtRowsSkeleton />
        </div>
      }
    >
      {({ book }) => (
        <div key={book.id} className="space-y-8">
          <DebtsTotal bookId={book.id} />
          <CardDebts book={book} />
          <Loans book={book} />
        </div>
      )}
    </FinancePage>
  );
}

const TotalSkeleton = () => <Skeleton className="h-14 w-full md:max-w-md" />;

function DebtsTotal({ bookId }: { bookId: string }) {
  const debts = useCardDebts(bookId);
  const loans = useLoans(bookId);
  if (showsOnlyError(debts) || showsOnlyError(loans)) return null;
  if (!debts.data || !loans.data) {
    return (
      <BlockSkeleton>
        <TotalSkeleton />
      </BlockSkeleton>
    );
  }
  return (
    <div className="space-y-1">
      <p className="text-lg font-semibold">
        Total em dívidas: <Money cents={debts.data.total + loans.data.total} />
      </p>
      <p className="text-sm text-muted-foreground">
        Cartões <Money cents={debts.data.total} /> · Empréstimos <Money cents={loans.data.total} />
      </p>
    </div>
  );
}
