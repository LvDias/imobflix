import { onlyTheTeam, teamMetadata } from "@/features/platform/api/only-the-team";
import { QueuePage } from "@/features/platform/components/queue-page";

export const generateMetadata = teamMetadata("CRECI");

export default async function Page() {
  await onlyTheTeam();
  return <QueuePage />;
}
