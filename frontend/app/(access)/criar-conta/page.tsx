import type { Metadata } from "next";
import { Suspense } from "react";
import { newAccounts, type AccountKind } from "@/components/shared/account-kind";
import { WaitingForAccount } from "@/features/customers/departure/components/my-arrivals-block";
import { CreateWorkspacePage } from "@/features/workspace/components/create-workspace-page";

type Props = { searchParams: Promise<{ tipo?: string | string[]; convite?: string | string[] }> };

const kinds = new Map<unknown, AccountKind>([
  ["imobiliaria", "agency"],
  ["individual", "individual"],
]);

export async function generateMetadata({ searchParams }: Props): Promise<Metadata> {
  const kind = kinds.get((await searchParams).tipo);
  return { title: kind ? newAccounts[kind].label : "Criar sua conta" };
}

export default function Page({ searchParams }: Props) {
  return (
    <Suspense>
      <Content searchParams={searchParams} />
    </Suspense>
  );
}

async function Content({ searchParams }: Props) {
  const { tipo, convite } = await searchParams;
  return <CreateWorkspacePage kind={kinds.get(tipo)} invited={convite === "conta"} waiting={<WaitingForAccount />} />;
}
