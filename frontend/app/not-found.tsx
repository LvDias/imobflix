import { AppShell } from "@/components/shared/app-shell";
import { PageNotFound } from "@/components/shared/page-not-found";
import { PageProviders } from "@/components/shared/page-providers";

export const metadata = { title: "Página não encontrada" };

export default function NotFound() {
  return (
    <PageProviders>
      <AppShell>
        <PageNotFound />
      </AppShell>
    </PageProviders>
  );
}
