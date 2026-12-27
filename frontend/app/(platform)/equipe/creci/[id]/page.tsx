import { onlyTheTeam, teamMetadata } from "@/features/platform/api/only-the-team";
import { CasePage } from "@/features/platform/components/case-page";

// Without the name of the person: the browser keeps the titles in its history.
export const generateMetadata = teamMetadata("Conferência");

export default async function Page({ params }: { params: Promise<{ id: string }> }) {
  await onlyTheTeam();
  const { id } = await params;
  return <CasePage key={id} id={id} />;
}
