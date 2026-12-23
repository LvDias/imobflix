import Link from "next/link";

// For who has no active account, and so no menu to get there.
export function SecurityLink() {
  return (
    <Link href="/configuracoes/seguranca" className="inline-flex min-h-11 items-center text-sm text-primary underline">
      Segurança do seu acesso
    </Link>
  );
}
