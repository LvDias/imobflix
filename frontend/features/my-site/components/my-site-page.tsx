"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { EditButton } from "@/components/shared/edit-button";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, isStale } from "@/components/shared/failure-text";
import { FormSheet, isUnconfirmed, SheetPage } from "@/components/shared/form-sheet";
import { formatDay } from "@/components/shared/dates";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import type { Preview } from "@/components/shared/listing-copy/offer-review";
import { useOwnBroker } from "@/components/shared/listing-copy/use-own-property";
import { LoadingRows } from "@/components/shared/loading-rows";
import { LoadFailure } from "@/components/shared/load-failure";
import { changeNotSaved, pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { PageNotFound } from "@/components/shared/page-not-found";
import { OpenAllButton, RecordRows, RowGroup, RowNote } from "@/components/shared/record-rows";
import { RecordSection } from "@/components/shared/record-section";
import { shownElement, shownTitle } from "@/components/shared/shown-element";
import { refusalOf } from "@/components/shared/use-refused-record";
import { useSheet, type SheetControl } from "@/components/shared/use-sheet";
import { Value, Values } from "@/components/shared/values";
import { Button } from "@/components/ui/button";
import { currentUserKey } from "@/lib/session";
import { useMySite, useSiteForm, useSiteWrites, type MySite, type SiteForm } from "../api/use-my-site";
import { AddressForm } from "./address-form";
import type { Broker } from "./broker";
import { ContactForm } from "./contact-form";
import { FirstTime } from "./first-time";
import { ListingsSection } from "./listings-section";
import { LookForm } from "./look-form";
import type { Place } from "./missing";
import type { FormPlace } from "./setting-form";
import { siteAddress } from "./site-address";
import { SiteState, siteLinkId } from "./site-state";
import { accents, purposesText } from "./words";

export function MySitePage({
  Template,
  checking,
  Preview,
}: {
  // The row of another feature, which the route in app/ gives to this page.
  Template: React.ComponentType<{ site: MySite }>;
  // The property that the address asks to check.
  checking?: string;
  Preview?: Preview;
}) {
  const site = useMySite();
  const siteForm = useSiteForm();
  const broker = useOwnBroker();
  const queries = [site, siteForm, broker];
  const queryClient = useQueryClient();
  const refusal = queries.map(({ error }) => refusalOf(error)).find(Boolean);
  // Somebody turned it off with the page open: the menu finds out too.
  useEffect(() => {
    if (refusal === "gone") void queryClient.invalidateQueries({ queryKey: currentUserKey });
  }, [queryClient, refusal]);
  if (refusal === "gone") return <PageNotFound />;

  const isFetching = queries.some((query) => query.isFetching);
  const retry = () => {
    shownTitle()?.focus();
    for (const query of queries) if (query.isError) void query.refetch();
  };
  const data = site.data && siteForm.data && broker.data && { site: site.data, siteForm: siteForm.data, broker: broker.data };
  const content = () => {
    if (refusal) return <ErrorState {...pageForbidden} />;
    if (data) {
      return (
        <>
          {queries.some((query) => query.isRefetchError) && (
            <LoadFailure retrying={isFetching} onRetry={retry}>
              Não foi possível atualizar.
            </LoadFailure>
          )}
          <Content {...data} Template={Template} checking={checking} Preview={Preview} />
        </>
      );
    }
    if (queries.some((query) => query.isError)) {
      return <ErrorState description="Não foi possível carregar o seu site." retrying={isFetching} onRetry={retry} />;
    }
    return <LoadingRows rows={5} />;
  };
  return (
    <SheetPage value="my-site">
      <div className="max-w-3xl space-y-6">{content()}</div>
    </SheetPage>
  );
}

type Data = { site: MySite; siteForm: SiteForm; broker: Broker };
type ContentProps = Data & { Template: React.ComponentType<{ site: MySite }>; checking?: string; Preview?: Preview };

function Content(props: ContentProps) {
  const { site, siteForm } = props;
  // Nothing of it says that the last step was seen: with an address and a way to be reached, the page takes over.
  const [isFirstTime, setFirstTime] = useState(!site.address || siteForm.version === 0);
  if (!isFirstTime) return <Settings {...props} />;
  return (
    <FirstTime
      {...props}
      onDone={() => {
        setFirstTime(false);
        setTimeout(() => (shownElement(`#${siteLinkId}`) ?? shownTitle())?.focus());
      }}
    />
  );
}

const titles = { address: "Endereço", look: "Aparência", contact: "Contato" };

function Settings({ site, siteForm, broker, Template, checking, Preview }: ContentProps) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const sheets: Record<Place, SheetControl> = {
    address: useSheet(headingRef),
    look: useSheet(headingRef),
    contact: useSheet(headingRef),
  };
  const { chosen, shown, waiting_check: waiting } = site.listings;
  function solve(place: Place, opener: HTMLElement) {
    sheets[place].show(opener);
    // Solved, its button is gone: the state of the site says what is still missing.
    sheets[place].landOn(() => (opener.isConnected ? opener : shownElement("#estado-do-site")));
  }
  const edit = (place: Place, label?: string) => (
    <EditButton label={label} of={titles[place]} onClick={(event) => sheets[place].show(event.currentTarget)} />
  );
  const phone = site.whatsapp && formatInternationalPhone(`+${site.whatsapp}`);
  const formText = site.has_active_form ? "Formulário ligado" : "Formulário desligado";
  return (
    <>
      <PageHeader title="Meu site" />
      <SiteState {...{ site, siteForm, broker }} onSolve={solve} />
      <RecordRows placesButton>
        <OpenAllButton />
        <RowGroup>
          <RecordSection
            id="imoveis-no-site"
            title="Imóveis no site"
            headingRef={headingRef}
            summary={chosen === 0 ? "Nenhum imóvel" : [`${shown} no site · ${chosen - shown} fora`, purposesText(site)].filter(Boolean).join(" · ")}
            opensFor={checking}
          >
            <RowNote text={waiting > 0 && `${waiting} para conferir`} />
            <ListingsSection site={site} headingRef={headingRef} checking={checking} Preview={Preview} />
          </RecordSection>
          <RecordSection id="endereco" title={titles.address} summary={site.address ?? ""} action={edit("address", "Alterar")}>
            <p className="text-sm wrap-anywhere">{siteAddress(site.address ?? "")}</p>
          </RecordSection>
          <RecordSection
            id="aparencia"
            title={titles.look}
            summary={`${accents[site.accent].name} · ${site.portrait ? "com foto" : "sem foto"}`}
            action={edit("look")}
          >
            <Look site={site} broker={broker} />
          </RecordSection>
          <RecordSection
            id="contato"
            title={titles.contact}
            summary={[formText, phone].filter(Boolean).join(" · ")}
            action={edit("contact")}
          >
            <Values>
              <Value label="WhatsApp do site">{phone}</Value>
              <Value label="Formulário">{site.has_active_form ? "Ligado" : "Desligado"}</Value>
              {site.has_active_form && (
                <>
                  <Value label="Texto da autorização" wide>
                    {siteForm.consent_text}
                  </Value>
                  <Value label="Política de privacidade" wide>
                    {siteForm.policy_url}
                  </Value>
                </>
              )}
            </Values>
          </RecordSection>
          <Template site={site} />
        </RowGroup>
      </RecordRows>
      <SettingSheet title="Alterar endereço" control={sheets.address}>
        {(place) => <NewAddress {...place} site={site} />}
      </SettingSheet>
      <SettingSheet title="Editar aparência" control={sheets.look}>
        {(place) => <LookForm {...place} site={site} broker={broker} />}
      </SettingSheet>
      <SettingSheet title="Editar contato" control={sheets.contact}>
        {(place) => <ContactForm {...place} site={site} siteForm={siteForm} broker={broker} />}
      </SettingSheet>
    </>
  );
}

// Reading again after a conflict starts the form over, with what is saved now.
function SettingSheet({
  title,
  control: { sheet },
  children,
}: {
  title: string;
  control: SheetControl;
  children: (place: FormPlace) => React.ReactNode;
}) {
  const { reload } = useSiteWrites();
  const [turn, setTurn] = useState(0);
  return (
    <FormSheet title={title} {...sheet}>
      <div key={turn} className="space-y-6">
        {children({
          onSaved: () => sheet.onOpenChange(false),
          onReload: async () => {
            await reload();
            setTurn((last) => last + 1);
          },
        })}
      </div>
    </FormSheet>
  );
}

function NewAddress({ site, ...place }: FormPlace & { site: MySite }) {
  // As it was opened: the fifth change is saved before the sheet closes, and does not say that it was refused.
  const [{ address_changes_left: left, next_address_change_on: next }] = useState(site);
  if (left === 0) {
    return (
      <p className="text-sm">
        Você já mudou o endereço 5 vezes nos últimos 12 meses.{next && ` Vai poder mudar de novo em ${formatDay(next)}.`}
      </p>
    );
  }
  return <AddressForm {...place} site={site} />;
}

function portraitFailure(error: Error) {
  if (isUnconfirmed(error)) return "Não deu para confirmar a troca da foto. Confira antes de repetir.";
  return isStale(error) ? changeNotSaved : failureText(error);
}

function Look({ site, broker }: { site: MySite; broker: Broker }) {
  const { usePortrait: savePortrait } = useSiteWrites();
  const [isPending, setPending] = useState(false);
  const [failure, setFailure] = useState<string>();
  const image = site.portrait?.images[0];

  async function takeNew() {
    if (isPending) return;
    setPending(true);
    setFailure(undefined);
    try {
      await savePortrait({ version: site.version, is_used: true });
      shownElement("#aparencia")?.focus();
    } catch (error) {
      if (error instanceof Error) setFailure(portraitFailure(error));
    } finally {
      setPending(false);
    }
  }

  return (
    <>
      <Values>
        <Value label="Cor do site">{accents[site.accent].name}</Value>
        <Value label="Foto">
          {/* eslint-disable-next-line @next/next/no-img-element -- already in the size that is shown. */}
          {image ? <img src={image.url} alt="Sua foto no site" className="size-20 rounded-md object-cover" /> : "Sem foto"}
        </Value>
        <Value label="Frase de abertura" wide>
          {site.headline}
        </Value>
        <Value label="Apresentação, do seu perfil" wide>
          {broker.presentation}
        </Value>
      </Values>
      {site.portrait?.is_outdated && broker.photo_url && (
        <div className="space-y-2 text-sm">
          <p>
            A foto do seu perfil mudou. O site ainda mostra a anterior. Depois da troca, quem já abriu o site pode ver a anterior por até
            1 hora.
          </p>
          {/* The browser asks the storage directly: the image cache of Next would keep a copy. */}
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img src={broker.photo_url} alt="Foto nova do seu perfil" className="size-20 rounded-md object-cover" />
          <Button variant="outline" className="h-11 aria-disabled:opacity-50 md:h-9" aria-disabled={isPending} onClick={() => void takeNew()}>
            {isPending ? "Trocando…" : "Usar a nova"}
          </Button>
          <p role="status" className="empty:sr-only">
            {failure}
          </p>
        </div>
      )}
    </>
  );
}
