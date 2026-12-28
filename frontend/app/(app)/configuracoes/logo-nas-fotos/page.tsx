import type { Metadata } from "next";
import { PhotoLogoOnly } from "@/components/shared/page-permission";
import { PhotoLogoPage } from "@/features/properties/photo-logo/components/photo-logo-page";

export const metadata: Metadata = { title: "Logo nas fotos" };

export default function Page() {
  return (
    <PhotoLogoOnly>
      <PhotoLogoPage />
    </PhotoLogoOnly>
  );
}
