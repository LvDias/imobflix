"use client";

import { FirstStep } from "@/components/shared/first-step";
import { useCurrentUser } from "@/lib/session";
import { useChargeNotices } from "../api/use-counts";

export function FirstStepsBook() {
  const { data: user } = useCurrentUser();
  return user?.workspace?.permissions.includes("finance:manage") ? <CreateBook /> : null;
}

function CreateBook() {
  const { data } = useChargeNotices();
  if (data?.books.length !== 0) return null;
  return (
    <FirstStep href="/financeiro/ajustes?secao=livros&novo=1" text="Organize as contas da empresa e as pessoais">
      Criar livro
    </FirstStep>
  );
}
