import { AccessHeader } from "@/components/shared/access-header";
import { PageProviders } from "@/components/shared/page-providers";

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <PageProviders>
      <AccessHeader />
      <main className="mx-auto w-full max-w-md px-4 py-6 md:mb-16 md:rounded-xl md:border md:bg-card md:p-6 md:text-card-foreground md:shadow-sm">
        {children}
      </main>
    </PageProviders>
  );
}
