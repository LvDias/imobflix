import { AppShell } from "@/components/shared/app-shell";
import { PagePermission } from "@/components/shared/page-permission";
import { SessionGuard } from "@/features/session/components/session-guard";

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <AppShell>
      <SessionGuard>
        <PagePermission>{children}</PagePermission>
      </SessionGuard>
    </AppShell>
  );
}
