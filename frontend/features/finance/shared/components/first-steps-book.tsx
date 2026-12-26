"use client";

import { FirstStep } from "@/components/shared/first-step";
import { useCurrentUser } from "@/lib/session";
import { useChargeNotices, useIsBookEmpty } from "../api/use-counts";

export function FirstStepsBook() {
  const { data: user } = useCurrentUser();
  return user?.workspace?.permissions.includes("finance:manage") ? <Steps /> : null;
}

function Steps() {
  const { data } = useChargeNotices();
  // With two books the person already knows the way, and each one would be another reading.
  if (data?.books.length === 1) return <FirstEntry bookId={data.books[0].book.id} />;
  if (data?.books.length !== 0) return null;
  return (
    <FirstStep href="/financeiro/ajustes?secao=livros&novo=1" text="Para receber as suas comissões e controlar o dinheiro">
      Criar livro
    </FirstStep>
  );
}

function FirstEntry({ bookId }: { bookId: string }) {
  const { data: isEmpty, isPending } = useIsBookEmpty(bookId);
  // The lines come together: the card waits for this one.
  if (isPending) return <span data-loading hidden />;
  if (!isEmpty) return null;
  return (
    <FirstStep href={`/financeiro/lancamentos?livro=${bookId}&novo=1`} text="Seu livro ainda está vazio">
      Novo lançamento
    </FirstStep>
  );
}
