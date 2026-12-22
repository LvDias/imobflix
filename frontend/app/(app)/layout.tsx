import { AppShell } from "@/components/shared/app-shell";
import { SessionGuard } from "@/features/session/components/session-guard";

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <AppShell>
      <SessionGuard>{children}</SessionGuard>
    </AppShell>
  );
}
