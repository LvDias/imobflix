"use client";

import { api, ApiError } from "@/lib/api/client";
import { maxResults, pickableClass, SearchBox, type SearchProps } from "../../search/components/search-box";
import { counted } from "../../shared/format";
import { developmentsKey } from "../api/use-developments";
import { lowestPriceText } from "../format";

async function find(text: string, signal: AbortSignal) {
  const query = { text, per_page: maxResults };
  const { data, error, response } = await api.GET("/api/developments", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return { total: data.meta.total, rows: data.data };
}

function resultText(total: number) {
  if (total === 0) return "Nenhum empreendimento encontrado.";
  return counted(total, "empreendimento encontrado.", "empreendimentos encontrados.");
}

export function DevelopmentSearch({ onPick, ...props }: SearchProps<{ id: string; name: string; developer_name: string }>) {
  return (
    <SearchBox
      {...props}
      label="Buscar por empreendimento ou construtora"
      listLabel="Empreendimentos encontrados"
      refusal="Aqui não dá para buscar por CPF ou CNPJ."
      resultText={resultText}
      register={{ href: "/imoveis/empreendimentos?novo=1", label: "Cadastrar empreendimento" }}
      queryKey={developmentsKey}
      find={find}
    >
      {(development) => {
        const { developer_name, district, id, name } = development;
        return (
          <button type="button" className={pickableClass} onClick={() => onPick({ id, name, developer_name })}>
            <span className="line-clamp-2 font-semibold wrap-anywhere">{name}</span>
            <span className="text-muted-foreground wrap-anywhere">
              {developer_name} · {district}
            </span>
            <span className="tabular-nums">{lowestPriceText(development)}</span>
          </button>
        );
      }}
    </SearchBox>
  );
}
