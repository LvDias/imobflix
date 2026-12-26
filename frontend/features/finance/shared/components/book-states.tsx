"use client";

import Link from "next/link";
import { BookLock, BookX, Wallet } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";
import { useCurrentUser } from "@/lib/session";
import { useFinanceAddress } from "./use-finance-address";

export const whatIsBook = "É onde você anota o que entra e o que sai. Você pode ter um da empresa e um pessoal.";

export function NoBooks() {
  const { data: user } = useCurrentUser();
  if (!user?.workspace?.permissions.includes("finance:manage")) {
    return (
      <EmptyState
        icon={BookLock}
        title="Nenhum livro liberado para você"
        description="Peça ao titular da conta para liberar o acesso a um livro."
      />
    );
  }
  return (
    <EmptyState
      icon={Wallet}
      title="Comece criando um livro"
      description={whatIsBook}
      action={
        <Button asChild className="h-11 md:h-9">
          <Link href="/financeiro/ajustes?secao=livros&novo=1">Criar livro</Link>
        </Button>
      }
    />
  );
}

export function BookNotFound({ onLeave }: { onLeave?: () => void }) {
  const { openBook } = useFinanceAddress();
  return (
    <EmptyState
      icon={BookX}
      title="Livro não encontrado"
      description="Ele pode ter sido removido, ou você não tem acesso a ele."
      action={
        <Button
          className="h-11 md:h-9"
          onClick={() => {
            document.querySelector("h1")?.focus();
            onLeave?.();
            openBook(null);
          }}
        >
          Ver meus livros
        </Button>
      }
    />
  );
}
