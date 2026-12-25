"use client";

import { ExternalLink } from "lucide-react";
import { useState } from "react";
import { focusOnMount } from "@/components/shared/failure-text";
import { sameNameOf, type SameDevelopment } from "../api/use-developments";

type Place = { name: string; state: string; city: string };
const keyOf = ({ city, name, state }: Place) => JSON.stringify([name.trim(), state, city.trim()]);

// Nothing is saved at the first press. Changing the name or the city takes the question away, and the next save asks again.
export function useSameName() {
  const [asked, setAsked] = useState<{ key: string; development: SameDevelopment }>();
  return {
    async save<Saved>(place: Place, send: (accepts: { accepts_same_name?: true }) => Promise<Saved>) {
      const key = keyOf(place);
      try {
        return await send(asked?.key === key ? { accepts_same_name: true } : {});
      } catch (error) {
        const development = sameNameOf(error);
        if (development) setAsked({ key, development });
        throw error;
      }
    },
    questionFor(place: Place) {
      const development = asked?.key === keyOf(place) ? asked.development : undefined;
      return development
        ? { saveLabel: "Salvar mesmo assim", notice: <SameName key={development.id} development={development} /> }
        : {};
    },
  };
}

function SameName({ development: { developer_name, district, id, name } }: { development: SameDevelopment }) {
  return (
    <div
      ref={focusOnMount}
      tabIndex={-1}
      role="group"
      aria-label="Este empreendimento já está cadastrado?"
      className="space-y-2 rounded-lg border p-4 text-sm"
    >
      <p className="font-semibold">Este empreendimento já está cadastrado?</p>
      <p className="wrap-anywhere">
        <a
          href={`/imoveis/empreendimentos/${id}`}
          target="_blank"
          rel="noopener"
          aria-label={`${name}, ${district} (abre em nova aba)`}
          className="inline-flex min-h-6 items-center gap-1 text-primary underline"
        >
          {name}, {district}
          <ExternalLink className="size-3.5 shrink-0" aria-hidden />
        </a>
        . {developer_name}.
      </p>
    </div>
  );
}
