import type { Metadata } from "next";
import { TemplateRowExample } from "@/e2e/template-row-example";

export const metadata: Metadata = { title: "Modelo do site" };

export default function Page() {
  return <TemplateRowExample />;
}
