import type { Metadata } from "next";
import { Suspense } from "react";
import { ProfilePage } from "@/features/profile/components/profile-page";

export const metadata: Metadata = { title: "Perfil" };

export default function Page() {
  return (
    <Suspense>
      <ProfilePage />
    </Suspense>
  );
}
