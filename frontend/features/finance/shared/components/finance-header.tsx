import { PageHeader } from "@/components/shared/page-header";
import { FinanceNav } from "./finance-nav";

export function FinanceHeader({
  pickers,
  nav = true,
  ...header
}: Omit<React.ComponentProps<typeof PageHeader>, "before"> & { pickers?: React.ReactNode; nav?: boolean }) {
  return (
    <div className="space-y-4">
      <PageHeader {...header} />
      {pickers && <div className="flex flex-col gap-3 md:flex-row md:items-end md:gap-4">{pickers}</div>}
      {nav && <FinanceNav />}
    </div>
  );
}
