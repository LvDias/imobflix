"use client";

import { FirstStep } from "@/components/shared/first-step";
import { useCurrentUser } from "@/lib/session";
import { useDevelopments } from "../../developments/api/use-developments";
import { useProperties, usePropertyPermissions } from "../../shared/api/use-properties";

// Until the first property or development of the account.
export function FirstStepsProperties() {
  const { data: user } = useCurrentUser();
  const { canWrite } = usePropertyPermissions();
  if (!user?.properties_enabled || !canWrite) return null;
  return <Steps hasDevelopments={user.developments_enabled === true} />;
}

function Steps({ hasDevelopments }: { hasDevelopments: boolean }) {
  const properties = useProperties({ filters: { status: "all" }, page: 1, perPage: 1 });
  const noProperty = properties.data?.meta.total === 0;
  const developments = useDevelopments({}, 1, noProperty && hasDevelopments);
  // The lines come together: the card waits for this one.
  if (properties.isPending || (noProperty && hasDevelopments && developments.isPending)) return <span data-loading hidden />;
  if (!noProperty || (hasDevelopments && developments.data?.meta.total !== 0)) return null;
  return (
    <>
      <FirstStep href="/imoveis?novo=1" text="Imóvel para vender, para alugar ou já alugado">
        Cadastrar imóvel
      </FirstStep>
      {hasDevelopments && (
        <FirstStep href="/imoveis/empreendimentos?novo=1" text="Lançamento de uma construtora, com plantas e preços">
          Cadastrar empreendimento
        </FirstStep>
      )}
    </>
  );
}
