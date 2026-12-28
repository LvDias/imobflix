import type { Metadata } from "next";
import { Suspense } from "react";
import { ProfileWithAi } from "./profile-with-ai";

export const metadata: Metadata = { title: "Perfil" };

export default function Page() {
  return (
    <Suspense>
      <ProfileWithAi />
    </Suspense>
  );
}
