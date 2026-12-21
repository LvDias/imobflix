import Link from "next/link";
import { ArrowLeft } from "lucide-react";

export function SettingsBackLink() {
  return (
    <Link
      href="/configuracoes"
      className="inline-flex h-11 items-center gap-1 rounded-md text-sm text-primary hover:underline md:h-auto"
    >
      <ArrowLeft className="size-4" aria-hidden />
      Configurações
    </Link>
  );
}
