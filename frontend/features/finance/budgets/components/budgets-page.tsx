"use client";

import { Skeleton } from "@/components/ui/skeleton";
import { FinancePage } from "../../shared/components/finance-page";
import { BudgetsSection, BudgetsSkeleton } from "./budgets-section";
import { ReserveSection } from "./reserve-section";

const columns = "grid items-start gap-8 lg:grid-cols-3 [&>*]:min-w-0 lg:[&>:first-child]:col-span-2";

export function BudgetsPage() {
  return (
    <FinancePage title="Metas" period="month" skeleton={<PageSkeleton />}>
      {({ book, period }) => (
        <div className={columns}>
          <BudgetsSection key={`metas-${book.id}`} book={book} period={period} />
          <ReserveSection key={`reserva-${book.id}`} book={book} />
        </div>
      )}
    </FinancePage>
  );
}

function PageSkeleton() {
  return (
    <div className={columns}>
      <BudgetsSkeleton />
      <Skeleton className="h-72 w-full" />
    </div>
  );
}
