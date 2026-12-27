import { PageProviders } from "@/components/shared/page-providers";
import { SessionGuard } from "@/features/session/components/session-guard";
import { brandName } from "@/lib/brand";

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <PageProviders>
      <header className="flex h-14 items-center border-b bg-background px-4 text-base font-semibold">{brandName}</header>
      <main id="conteudo" tabIndex={-1} className="mx-auto w-full max-w-2xl px-4 py-6">
        <SessionGuard>{children}</SessionGuard>
      </main>
    </PageProviders>
  );
}
