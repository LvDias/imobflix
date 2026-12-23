import { AppShell } from "@/components/shared/app-shell";
import { PagePermission } from "@/components/shared/page-permission";
import { ErasureWatch } from "@/features/customers/privacy/components/erasure-watch";
import { FinanceMenuCount } from "@/features/finance/shared/components/finance-menu-count";
import { SessionGuard } from "@/features/session/components/session-guard";

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <AppShell counters={{ "/financeiro": <FinanceMenuCount /> }}>
      <SessionGuard>
        <PagePermission>
          <ErasureWatch>{children}</ErasureWatch>
        </PagePermission>
      </SessionGuard>
    </AppShell>
  );
}
