import Link from "next/link";
import { brandName } from "@/lib/brand";

export function AccessHeader() {
  return (
    <header className="flex min-h-14 items-center px-4 md:h-16 md:px-6">
      <Link href="/entrar" className="inline-flex min-h-11 items-center rounded-md text-base font-semibold">
        {brandName}
      </Link>
    </header>
  );
}
