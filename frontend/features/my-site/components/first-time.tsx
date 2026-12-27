"use client";

import { cn } from "cn";
import { useId, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { Preview } from "@/components/shared/listing-copy/offer-review";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { useSiteWrites, type MySite, type SiteForm } from "../api/use-my-site";
import { AddressForm } from "./address-form";
import type { Broker } from "./broker";
import { ContactForm } from "./contact-form";
import { ListingsSection } from "./listings-section";
import { LookForm } from "./look-form";
import type { Place } from "./missing";
import { PreviewLink, TurnOn } from "./site-state";

const steps = ["Endereço", "Aparência", "Contato", "Imóveis"];
const stepOf: Record<Place, number> = { address: 0, look: 1, contact: 2 };

// Nothing says that the look was seen: only what differs from how it starts.
function firstUnfinished({ accent, address, headline, portrait }: MySite) {
  if (!address) return 0;
  return accent !== "black" || headline || portrait ? 2 : 1;
}

export function FirstTime({
  site,
  siteForm,
  broker,
  onDone,
  Preview,
}: {
  site: MySite;
  siteForm: SiteForm;
  broker: Broker;
  onDone: () => void;
  Preview?: Preview;
}) {
  const id = useId();
  const { reload } = useSiteWrites();
  const [current, setCurrent] = useState(() => firstUnfinished(site));
  const [turn, setTurn] = useState(0);
  const [wantsToFinish, setWantsToFinish] = useState(false);
  const headingRef = useRef<HTMLHeadingElement>(null);

  function show(step: number) {
    flushSync(() => setCurrent(step));
    headingRef.current?.focus();
  }

  const place = {
    onSaved: () => show(current + 1),
    onReload: async () => {
      await reload();
      setTurn((last) => last + 1);
    },
    step: { name: steps[current], onBack: current > 0 ? () => show(current - 1) : undefined },
  };
  const isReady = wantsToFinish || site.listings.chosen > 0;
  return (
    <>
      <PageHeader title="Meu site" description="Monte em quatro passos. Nada aparece para o público até você ligar." />
      <div className="space-y-3">
        <p id={`${id}-position`} className="text-sm text-muted-foreground tabular-nums">
          Etapa {current + 1} de {steps.length}
        </p>
        <div className="flex gap-1" aria-hidden>
          {steps.map((step, index) => (
            <span key={step} className={cn("h-1 flex-1 rounded-full", index <= current ? "bg-primary" : "bg-muted")} />
          ))}
        </div>
        <h2 ref={headingRef} tabIndex={-1} aria-describedby={`${id}-position`} className="scroll-mt-24 text-lg font-semibold">
          {steps[current]}
        </h2>
      </div>
      <div key={`${current} ${turn}`} className="space-y-6">
        {current === 0 && <AddressForm {...place} site={site} />}
        {current === 1 && <LookForm {...place} site={site} broker={broker} />}
        {current === 2 && <ContactForm {...place} site={site} siteForm={siteForm} broker={broker} />}
        {current === 3 && (
          <>
            <ListingsSection site={site} headingRef={headingRef} Preview={Preview} />
            {isReady ? (
              <div className="space-y-4 rounded-xl border p-4">
                <p className="font-semibold">Seu site está pronto para conferir.</p>
                <PreviewLink />
                <TurnOn {...{ site, siteForm, broker, headingRef }} onSolve={(wanted) => show(stepOf[wanted])} onTurnedOn={onDone} />
              </div>
            ) : (
              <Button
                variant="outline"
                className="h-11"
                onClick={() => {
                  flushSync(() => setWantsToFinish(true));
                  headingRef.current?.focus();
                }}
              >
                Pular por enquanto
              </Button>
            )}
            <div className="flex flex-wrap gap-3">
              <Button variant="outline" className="h-11" onClick={() => show(2)}>
                Voltar
              </Button>
              {isReady && (
                <Button variant="ghost" className="h-11" onClick={onDone}>
                  Ligar depois
                </Button>
              )}
            </div>
          </>
        )}
      </div>
    </>
  );
}
