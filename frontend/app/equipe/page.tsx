import { redirect } from "next/navigation";
import { onlyTheTeam, teamMetadata } from "@/features/platform/api/only-the-team";

export const generateMetadata = teamMetadata("CRECI");

// Out of `(platform)`: its layout draws a page only after the entry, and the redirect would wait for it.
export default async function Page() {
  await onlyTheTeam();
  redirect("/equipe/creci");
}
