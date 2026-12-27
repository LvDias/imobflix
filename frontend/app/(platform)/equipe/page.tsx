import { redirect } from "next/navigation";
import { onlyTheTeam, teamMetadata } from "@/features/platform/api/only-the-team";

export const generateMetadata = teamMetadata("CRECI");

export default async function Page() {
  await onlyTheTeam();
  redirect("/equipe/creci");
}
