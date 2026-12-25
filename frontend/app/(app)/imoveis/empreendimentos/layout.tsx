import { DevelopmentsOnly } from "@/components/shared/page-permission";

export default function Layout({ children }: { children: React.ReactNode }) {
  return <DevelopmentsOnly>{children}</DevelopmentsOnly>;
}
