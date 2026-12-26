"use client";

import { RemovedPage } from "../../removed/components/removed-page";
import { formatPlace } from "../../shared/format";
import { useDevelopmentWrites, useRemovedDevelopments } from "../api/use-developments";

const texts = {
  title: "Empreendimentos removidos",
  back: { href: "/imoveis/empreendimentos", label: "Empreendimentos" },
  what: "os empreendimentos removidos",
  empty: {
    title: "Nenhum empreendimento removido",
    description: "Se você remover um empreendimento, ele aparece aqui.",
  },
  restored: "Empreendimento restaurado.",
  one: "o empreendimento",
};

export function RemovedDevelopmentsPage() {
  const { restore } = useDevelopmentWrites();
  return (
    <RemovedPage
      texts={texts}
      useRemoved={useRemovedDevelopments}
      restore={restore}
      toRecord={({ developer_name, name, ...development }) => ({
        ...development,
        title: name,
        shortName: name,
        details: `${developer_name} · ${formatPlace(development)}`,
      })}
    />
  );
}
