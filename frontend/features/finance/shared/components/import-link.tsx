import Link from "next/link";
import { Button } from "@/components/ui/button";
import { useFinanceAddress } from "./use-finance-address";

export function ImportLink({ className }: { className?: string }) {
  const { href } = useFinanceAddress();
  return (
    <Button asChild variant="outline" className={className ?? "h-11 md:h-9"}>
      <Link href={href("/financeiro/importar")}>Importar extrato</Link>
    </Button>
  );
}

// In the header of a page, with the formats that it reads.
export function HeaderImportLink() {
  const { href } = useFinanceAddress();
  return (
    <Button asChild variant="outline" className="h-11 max-md:flex-1 max-md:flex-col max-md:gap-0 md:h-9 md:gap-1">
      <Link href={href("/financeiro/importar")} aria-label="Importar extrato, OFX ou CSV">
        Importar extrato{" "}
        <span className="text-xs font-normal md:hidden">OFX ou CSV</span>
        <span className="max-md:hidden">(OFX ou CSV)</span>
      </Link>
    </Button>
  );
}
