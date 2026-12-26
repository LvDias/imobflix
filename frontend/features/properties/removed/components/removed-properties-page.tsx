"use client";

import { useRemovedProperties, useRestore } from "../../shared/api/use-removed";
import { formatPlace } from "../../shared/format";
import { RemovedPage } from "./removed-page";

const texts = {
  title: "Imóveis removidos",
  back: { href: "/imoveis", label: "Imóveis" },
  what: "os imóveis removidos",
  empty: { title: "Nenhum imóvel removido", description: "Se você remover um imóvel, ele aparece aqui." },
  restored: "Imóvel restaurado.",
  one: "o imóvel",
};

export function RemovedPropertiesPage() {
  const restore = useRestore();
  return (
    <RemovedPage
      texts={texts}
      useRemoved={useRemovedProperties}
      restore={restore}
      toRecord={({ code, ...property }) => ({
        ...property,
        shortName: code,
        details: (
          <>
            <span className="tabular-nums">{code}</span> · {formatPlace(property)}
          </>
        ),
      })}
    />
  );
}
