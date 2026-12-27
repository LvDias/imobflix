import { PageProviders } from "@/components/shared/page-providers";
import { onlyTheTeam } from "@/features/platform/api/only-the-team";
import { PlatformArea } from "@/features/platform/components/platform-area";

export default async function Layout({ children }: { children: React.ReactNode }) {
  await onlyTheTeam();
  return (
    <PageProviders>
      <PlatformArea>{children}</PlatformArea>
    </PageProviders>
  );
}
