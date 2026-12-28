import type { Metadata } from "next";
import { Suspense } from "react";
import { TemplateRow } from "@/features/broker-site/templates/template-row";
import { OfferView } from "@/features/catalogue/property/components/offer-view";
import { MySitePage } from "@/features/my-site/components/my-site-page";

export const metadata: Metadata = { title: "Meu site" };

type Search = Promise<{ conferir?: string | string[] }>;

export default function Page({ searchParams }: { searchParams: Search }) {
  return (
    <Suspense>
      {searchParams.then(({ conferir }) => (
        <MySitePage Template={TemplateRow} Preview={OfferView} checking={typeof conferir === "string" ? conferir : undefined} />
      ))}
    </Suspense>
  );
}
