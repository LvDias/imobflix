import { useCallback, useEffect, useState } from "react";
import { CopyButton } from "@/components/shared/copy-button";
import { Value, Values } from "@/components/shared/values";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { api } from "@/lib/api/client";
import { states } from "@/lib/states";
import type { CreciCase } from "../api/use-checks";
import { useMemoryPhoto } from "../api/use-memory-photo";
import { useArea } from "./area-context";
import { hasStatus, tooManyPhotos, typeOf } from "./check-texts";

export function ProfileData({ title, check }: { title: string; check: CreciCase }) {
  const { type, ending } = check.document;
  const isCompany = type === "cnpj";
  const state = states.find(({ code }) => code === check.creci_state);
  return (
    <section className="space-y-4">
      <h2 className="text-lg font-semibold">{title}</h2>
      {check.has_photo ? (
        <ProfilePhoto userId={check.user_id} name={check.full_name} />
      ) : (
        <p className="text-sm text-muted-foreground">Sem foto de perfil</p>
      )}
      <Values>
        <Value label="Nome completo">{check.full_name}</Value>
        <Value label="Nome profissional">{check.professional_name}</Value>
        <Value label="Número do CRECI">
          <span className="font-mono">{check.creci_number}</span>
          <span className="mt-2 block">
            <CopyButton text={check.creci_number}>Copiar</CopyButton>
          </span>
        </Value>
        <Value label="Estado (UF)">{state ? `${state.name} (${state.code})` : check.creci_state}</Value>
        <Value label="Tipo">{typeOf(check.creci_type)}</Value>
        <Value label={isCompany ? "CNPJ" : "CPF"}>
          {ending && (
            <>
              <span aria-hidden>
                {isCompany ? "••.•••.•••/••••-" : "•••.•••.•••-"}
                {ending}
              </span>
              <span className="sr-only">termina em {ending}</span>
            </>
          )}
        </Value>
      </Values>
    </section>
  );
}

const notOpened = "A foto do perfil não abriu.";

function ProfilePhoto({ userId, name }: { userId: string; name: string }) {
  const { ask } = useArea();
  const { address, read } = useMemoryPhoto();
  const [failure, setFailure] = useState<string>();
  const load = useCallback(async () => {
    try {
      const params = { path: { user_id: userId } };
      await read((signal) =>
        ask(() => api.GET("/api/platform/creci-checks/{user_id}/photo", { params, parseAs: "blob", signal })),
      );
    } catch (error) {
      setFailure(hasStatus(error, 429) ? tooManyPhotos(error) : notOpened);
    }
  }, [ask, read, userId]);
  // Not a query: its cache would keep the photo.
  useEffect(() => void load(), [load]);

  if (failure) {
    return (
      <div role="status" className="space-y-2 text-sm">
        <p>{failure}</p>
        <Button
          variant="outline"
          className="h-11 md:h-9"
          onClick={() => {
            setFailure(undefined);
            void load();
          }}
        >
          Tentar novamente
        </Button>
      </div>
    );
  }
  if (!address) return <Skeleton className="size-40" />;
  return (
    // eslint-disable-next-line @next/next/no-img-element
    <img
      src={address}
      alt={`Foto do perfil de ${name}`}
      className="size-40 rounded-md border object-cover print:hidden"
      onError={() => setFailure(notOpened)}
    />
  );
}
