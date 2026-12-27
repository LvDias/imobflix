"use client";

import { CircleCheck, CircleOff, ExternalLink, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useEffect, useId, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { CopyButton } from "@/components/shared/copy-button";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { failureText, focusOnMount, isStale } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { staleVersion } from "@/components/shared/messages";
import { shownElement } from "@/components/shared/shown-element";
import { StatusBadge, type Status } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useSiteWrites, type MySite, type SiteForm } from "../api/use-my-site";
import type { Broker } from "./broker";
import { ProfileLink } from "./look-form";
import { missingToTurnOn, type Missing, type Place } from "./missing";
import { siteAddress, siteLink } from "./site-address";
import { counted } from "./words";

export const siteLinkId = "endereco-do-site";

const states: Record<MySite["state"], Status> = {
  off: { label: "Desligado", icon: CircleOff, tone: "muted" },
  on: { label: "No ar", icon: CircleCheck, tone: "success" },
  closed: { label: "Fora do ar", icon: TriangleAlert, tone: "warning" },
};

type StateProps = { site: MySite; siteForm: SiteForm; broker: Broker; onSolve: (place: Place, opener: HTMLElement) => void };

export function SiteState(props: StateProps) {
  const { site, siteForm, broker } = props;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const moreId = useId();
  const [isOpen, setOpen] = useState(false);
  const lastState = useRef(site.state);
  const isOff = site.state === "off";
  const missing = missingToTurnOn(site, siteForm, broker);
  // After a lost answer the state changes by a reading, and takes with it the button that had the focus.
  useEffect(() => {
    if (lastState.current !== site.state && document.activeElement === document.body) headingRef.current?.focus();
    lastState.current = site.state;
  }, [site.state]);
  return (
    <section aria-labelledby="estado-do-site">
      <Card className="gap-4 p-4">
        <h2 id="estado-do-site" ref={headingRef} tabIndex={-1} className="sr-only">
          Estado do site
        </h2>
        <div role="status">
          <StatusBadge status={states[site.state]} />
        </div>
        {isOff && (
          <div className="space-y-2 text-sm">
            <p>Ninguém vê o seu site.</p>
            {site.off_reason === "restore" && (
              <p>
                O site foi desligado porque o Imobflix voltou para uma cópia de segurança. Confira os dados e os imóveis antes de ligar
                de novo.
              </p>
            )}
          </div>
        )}
        {site.state === "closed" && (
          <div className="space-y-3 text-sm">
            <p>O site está ligado, mas ninguém consegue abrir.</p>
            <Solutions missing={missing} withReason onSolve={props.onSolve} />
          </div>
        )}
        {!isOff && site.address && (
          <div className="space-y-2 text-sm">
            <a
              id={siteLinkId}
              href={siteLink(site.address)}
              target="_blank"
              rel="noopener"
              className="inline-flex min-h-11 max-w-full items-center gap-1 text-base text-primary underline wrap-anywhere md:min-h-0"
            >
              <span className="min-w-0">{siteAddress(site.address)}</span>
              <ExternalLink className="size-4 shrink-0" aria-hidden />{" "}
              <span className="sr-only">(abre em nova aba)</span>
            </a>
            {!site.is_indexed && <p className="text-muted-foreground">O Google ainda não mostra o seu site. Quem recebe o link consegue abrir.</p>}
          </div>
        )}
        <div className="flex flex-wrap items-start gap-3">
          {!isOff && site.address && <CopyButton text={siteLink(site.address)}>Copiar endereço</CopyButton>}
          <PreviewLink />
          {!isOff && (
            <Button
              variant="outline"
              className="h-11 md:h-9"
              aria-expanded={isOpen}
              aria-controls={moreId}
              onClick={() => setOpen(!isOpen)}
            >
              Mais ações
            </Button>
          )}
        </div>
        {isOff ? (
          <TurnOn {...props} headingRef={headingRef} />
        ) : (
          <div id={moreId} hidden={!isOpen}>
            <TurnOff site={site} headingRef={headingRef} />
          </div>
        )}
      </Card>
    </section>
  );
}

export function PreviewLink() {
  return (
    <Button asChild variant="outline" className="h-11 md:h-9">
      <Link href="/meu-site/previa" target="_blank">
        Ver prévia{" "}
        <span className="sr-only">(abre em nova aba)</span>
      </Link>
    </Button>
  );
}

function Solutions({
  missing,
  withReason = false,
  onSolve,
}: {
  missing: Missing[];
  withReason?: boolean;
  onSolve: StateProps["onSolve"];
}) {
  return (
    <ul className="space-y-2 text-sm">
      {missing.map((item) => (
        <li key={item.label} className="flex flex-wrap items-center gap-x-3 gap-y-1">
          {withReason && <span className="min-w-0 wrap-anywhere">{item.reason}</span>}
          {"place" in item ? (
            <Button
              type="button"
              variant="outline"
              className="h-auto min-h-11 whitespace-normal md:min-h-9"
              onClick={(event) => onSolve(item.place, event.currentTarget)}
            >
              {withReason ? "Resolver" : item.label}
              {withReason && <span className="sr-only">: {item.label}</span>}
            </Button>
          ) : (
            <ProfileLink step={item.step}>{withReason ? (item.step === "creci" ? "Conferir CRECI" : "Ir para o perfil") : item.label}</ProfileLink>
          )}
        </li>
      ))}
    </ul>
  );
}

function useTurn(site: MySite) {
  const { reload, turn } = useSiteWrites();
  const [failure, setFailure] = useState<Error>();
  const [isPending, setPending] = useState(false);
  async function send(is_on: boolean) {
    if (isPending) return false;
    setPending(true);
    setFailure(undefined);
    try {
      await turn({ is_on, version: site.version });
      return true;
    } catch (error) {
      if (error instanceof Error) setFailure(error);
      if (error instanceof Error && isStale(error)) void reload().catch(() => {});
      return false;
    } finally {
      setPending(false);
    }
  }
  return { failure, isPending, send };
}

function TurnFailure({ error, done }: { error: Error; done: string }) {
  const lost = `Não deu para confirmar se o site foi ${done}. Confira o estado acima antes de repetir.`;
  return (
    <div ref={focusOnMount} tabIndex={-1}>
      <FormAlert>{isUnconfirmed(error) ? lost : isStale(error) ? staleVersion.replace("Recarregue para ver", "Acima já está") : failureText(error)}</FormAlert>
    </div>
  );
}

export function TurnOn({
  site,
  siteForm,
  broker,
  onSolve,
  onTurnedOn,
  headingRef,
}: StateProps & {
  onTurnedOn?: () => void;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const { failure, isPending, send } = useTurn(site);
  const { closed, onClosed } = useWhenClosed();
  const missing = missingToTurnOn(site, siteForm, broker);
  const { shown } = site.listings;
  const listings = shown === 0 ? "nenhum imóvel por enquanto" : counted(shown, "imóvel", "imóveis");

  async function confirm() {
    const [isOn] = await Promise.all([send(true), closed()]);
    if (!isOn) return;
    toast.success("Seu site está no ar.");
    if (onTurnedOn) return onTurnedOn();
    // The address is on the page only from now on.
    setTimeout(() => shownElement(`#${siteLinkId}`)?.focus());
  }

  return (
    <div className="space-y-3">
      {failure && <TurnFailure error={failure} done="ligado" />}
      {missing.length > 0 ? (
        <>
          <p className="text-sm font-semibold">Falta para ligar:</p>
          <Solutions missing={missing} onSolve={onSolve} />
        </>
      ) : (
        <ConfirmDialog
          trigger={
            <Button className="h-11 aria-disabled:opacity-50 md:h-9" aria-disabled={isPending}>
              {isPending ? "Ligando…" : "Ligar site"}
            </Button>
          }
          title="Ligar o seu site?"
          description={`Qualquer pessoa com o endereço vai ver o seu nome, o CRECI${site.portrait ? ", a foto" : ""} e ${listings}.`}
          confirmLabel="Ligar"
          destructive={false}
          onConfirm={() => void confirm()}
          onClosed={onClosed}
          headingRef={headingRef}
        />
      )}
    </div>
  );
}

function TurnOff({ site, headingRef }: { site: MySite; headingRef: React.RefObject<HTMLElement | null> }) {
  const { failure, isPending, send } = useTurn(site);
  const { closed, onClosed } = useWhenClosed();

  async function confirm() {
    const [isOff] = await Promise.all([send(false), closed()]);
    if (!isOff) return;
    toast.success("Site desligado.");
    headingRef.current?.focus();
  }

  return (
    <div className="space-y-3">
      {failure && <TurnFailure error={failure} done="desligado" />}
      <ConfirmDialog
        trigger={
          <Button variant="outline" className="h-11 aria-disabled:opacity-50 md:h-9" aria-disabled={isPending}>
            {isPending ? "Desligando…" : "Desligar site"}
          </Button>
        }
        title="Desligar o seu site?"
        description={"Os endereços param de abrir agora. Seus textos e escolhas ficam guardados.\nQuem já abriu o site pode ver as fotos por até 1 hora."}
        confirmLabel="Desligar"
        onConfirm={() => void confirm()}
        onClosed={onClosed}
        headingRef={headingRef}
      />
    </div>
  );
}
