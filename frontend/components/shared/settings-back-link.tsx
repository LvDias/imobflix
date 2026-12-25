"use client";

import Link from "next/link";
import { ArrowLeft } from "lucide-react";
import { useCurrentUser } from "@/lib/session";

export function BackLink({ href, children }: { href: string; children: React.ReactNode }) {
  return (
    <Link
      href={href}
      className="inline-flex min-h-11 items-center gap-1 rounded-md text-sm text-primary underline md:min-h-0"
    >
      <ArrowLeft className="size-4" aria-hidden />
      {children}
    </Link>
  );
}

export function SettingsBackLink() {
  const { data: user } = useCurrentUser();
  // Configurações asks for an account; the start page takes who has none to the choice.
  if (user && !user.workspace) return <BackLink href="/">Voltar</BackLink>;
  return <BackLink href="/configuracoes">Configurações</BackLink>;
}
