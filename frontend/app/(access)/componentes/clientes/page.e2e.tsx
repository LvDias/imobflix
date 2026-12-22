import type { Metadata } from "next";
import { CustomersGallery } from "@/e2e/customers-gallery";

export const metadata: Metadata = { title: "Componentes de clientes" };

export default function Page() {
  return <CustomersGallery />;
}
