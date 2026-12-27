import { AccessHeader } from "@/components/shared/access-header";
import { PageProviders } from "@/components/shared/page-providers";

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <PageProviders>
      <AccessHeader />
      <main className="px-4 py-6 md:px-6">
        <div className="mx-auto max-w-prose space-y-6">{children}</div>
      </main>
    </PageProviders>
  );
}
