import type { Metadata } from "next";
import { Suspense } from "react";
import { ReviewsPage } from "@/features/customers/contacts/components/reviews-page";

export const metadata: Metadata = { title: "Quem trouxe: revisar" };

export default function Page() {
  return (
    <Suspense>
      <ReviewsPage />
    </Suspense>
  );
}
