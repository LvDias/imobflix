import { AreaPage } from "@/components/shared/area-watch";

// Not the layout: each page has its own, which stays with it when Next hides it.
export default function Template({ children }: { children: React.ReactNode }) {
  return <AreaPage area="finance">{children}</AreaPage>;
}
