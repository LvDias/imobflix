"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { BackLink } from "@/components/shared/back-link";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed, SheetPage, useLateFailure, useSheetPlace } from "@/components/shared/form-sheet";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { notFoundText, pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { OpenAllButton, OpenBlocks, RecordRows, RowGroup, useRows } from "@/components/shared/record-rows";
import { shownTitle } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { contactKey } from "@/features/customers/shared/api/contact-record";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { useBroughtBySomeoneElse, useCanMerge, useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import { useErasedRecord, useRefusal } from "@/components/shared/use-refused-record";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { ActivitySheet } from "@/features/customers/shared/components/activity-sheet";
import { formatDay } from "@/features/customers/shared/components/dates";
import { AskErasureProvider } from "@/features/customers/shared/components/ask-erasure";
import { FollowUpsBlock } from "@/features/customers/shared/components/follow-ups-block";
import { FollowUpProvider, useOfferFollowUp } from "@/features/customers/shared/components/follow-ups";
import { HoldNotice } from "@/features/customers/shared/components/hold";
import { useCanManagePrivacy, useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import type { PrivacyActionsType } from "@/features/customers/shared/components/privacy-slots";
import type { PropertySlots } from "@/features/customers/shared/components/property-slots";
import { ReachLinks } from "@/features/customers/shared/components/reach-links";
import { RefreshNotice, useIsWaitingForNetwork } from "@/features/customers/shared/components/refresh-notice";
import { RecordSection, SectionJump } from "@/features/customers/shared/components/record-section";
import { ApiError } from "@/lib/api/client";
import { useContact, useContactWrites, type Contact } from "../api/use-contacts";
import { useContactProperties, useContactRentals, useContactTimeline } from "../api/use-record";
import { ArrivalCard } from "./arrival-card";
import { ContactTags } from "./contact-tags";
import { AddressSection, ContactSection, DocumentsSection, PersonalSection, ProfileSection } from "./data-sections";
import { ErasureNotices } from "./erasure-notices";
import { FilesBlock } from "./files-block";
import { OwnershipSection } from "./ownership-section";
import { PropertiesBlock, RentalsBlock, useOwnBlock } from "./properties-block";
import { MatchingProperties, PropertySearchSection } from "./property-search-section";
import { DealsBlock, newDealPath, TimelineBlock } from "./record-lists";
import { MadeReferralsBlock, ReferralSection, ReferredPropertiesBlock } from "./referral-section";
import { RepeatedNotice } from "./repeated-notice";

export function ContactPage({
  id,
  PrivacyActions,
  PropertySearch,
}: {
  id: string;
  PrivacyActions?: PrivacyActionsType;
  PropertySearch?: PropertySlots["Search"];
}) {
  const query = useContact(id);
  const isWaiting = useIsWaitingForNetwork(query.isPaused);
  const inAgency = useIsInAgency();
  const refusal = useRefusal(id, query);
  const anonymizedOn = (!refusal && query.data?.anonymized_on) || undefined;
  const contact = refusal || anonymizedOn ? undefined : query.data;
  useErasedRecord(contactKey(id), Boolean(contact), refusal ?? (anonymizedOn ? "anonymized" : undefined));
  const refusedTitle = refusal === "gone" ? "Não encontramos este cliente" : pageForbidden.title;
  const whereItWent = inAgency
    ? "Ele pode ter sido removido, unido a outro cadastro ou passado para outra pessoa."
    : "Ele pode ter sido removido ou unido a outro cadastro.";

  function retry() {
    shownTitle()?.focus();
    void query.refetch();
  }

  return (
    <SheetPage value={id}>
      <div className="space-y-6">
        <PageHeader
          title={refusal ? refusedTitle : (query.data?.name ?? "Cliente")}
          description={
            refusal
              ? refusal === "gone"
                ? whereItWent
                : "Você não tem permissão para ver este cliente."
              : anonymizedOn && `Os dados foram apagados a pedido, em ${formatDay(anonymizedOn)}.`
          }
          before={<BackLink href="/clientes">Clientes</BackLink>}
          details={contact && <ContactTags profiles={contact.profiles} labels={contact.labels} />}
        />
        {refusal && (
          <Button asChild className="h-11 md:h-9">
            <Link href="/clientes">Ver clientes</Link>
          </Button>
        )}
        {!query.data && !refusal && query.isError && (
          <ErrorState
            description="Não foi possível carregar este cliente."
            retrying={query.isFetching}
            onRetry={retry}
          />
        )}
        {contact && <RefreshNotice query={query} onRetry={retry} />}
        {query.isPending &&
          !refusal &&
          (query.isPaused && !isWaiting ? <RefreshNotice query={query} onRetry={retry} /> : <LoadingRows rows={8} />)}
        {anonymizedOn && <DealsBlock id="negocios" title="Negócios" contactId={id} readOnly />}
        {contact && <Record contact={contact} PrivacyActions={PrivacyActions} PropertySearch={PropertySearch} />}
      </div>
    </SheetPage>
  );
}

function Actions({ contact }: { contact: Contact }) {
  const source = useFollowUpSource();
  return (
    <div className="flex flex-wrap gap-2">
      <Button asChild className="h-11 md:h-9">
        <Link href={newDealPath(contact.id)}>Novo negócio</Link>
      </Button>
      <FollowUpProvider source={source} fixed={{ contact: { id: contact.id, name: contact.name } }}>
        <RegisterContact contactId={contact.id} />
      </FollowUpProvider>
    </div>
  );
}

function RegisterContact({ contactId }: { contactId: string }) {
  const { register } = useContactTimeline(contactId);
  const [open, setOpen] = useState(false);
  const openerRef = useRef<HTMLButtonElement>(null);
  const offerFollowUp = useOfferFollowUp(openerRef);
  return (
    <ActivitySheet
      trigger={
        <Button ref={openerRef} variant="outline" className="h-11 md:h-9">
          Registrar contato
        </Button>
      }
      open={open}
      onOpenChange={setOpen}
      onSave={register}
      onSaved={offerFollowUp}
    />
  );
}

const titleRef = {
  get current() {
    return shownTitle();
  },
};

function Record({
  contact,
  PrivacyActions,
  PropertySearch,
}: {
  contact: Contact;
  PrivacyActions?: PrivacyActionsType;
  PropertySearch?: PropertySlots["Search"];
}) {
  const [mergeWith, setMergeWith] = useState<React.ComponentProps<PrivacyActionsType>["mergeWith"]>();
  const canMerge = useCanMerge(contact.origin);
  const { hold } = contact;
  const source = useFollowUpSource();
  const timeline = useContactTimeline(contact.id);
  const canSeeDocuments = useCanSeeDocuments();
  const { canRead: readsProperties, matchesCustomers } = usePropertyAccess();
  const owned = useContactProperties(contact.id);
  const rented = useContactRentals(contact.id);
  const { isShown: showsProperties, hadFocusRef: propertiesHadFocus } = useOwnBlock(contact.id, owned, readsProperties);
  const { isShown: showsRentals, hadFocusRef: rentalsHadFocus } = useOwnBlock(
    contact.id,
    rented,
    readsProperties && canSeeDocuments,
  );
  const contactId = contact.id;
  const mergeFrom =
    PrivacyActions && canMerge
      ? (other: { id: string; name: string }, opener: HTMLElement) => setMergeWith({ ...other, opener })
      : undefined;

  const data = [
    { id: "contato", title: "Contato", Section: ContactSection },
    ...(contact.origin ? [{ id: "atendimento", title: "Atendimento", Section: OwnershipSection }] : []),
    { id: "documentos", title: "Documentos pessoais", Section: DocumentsSection },
    ...(contact.contact_type === "company"
      ? []
      : [{ id: "sobre", title: "Sobre a pessoa", Section: PersonalSection }]),
    { id: "endereco", title: "Endereço", Section: AddressSection },
    { id: "perfil", title: "Perfil e origem", Section: ProfileSection },
    ...(matchesCustomers ? [{ id: "o-que-procura", title: "O que procura", Section: PropertySearchSection }] : []),
    ...(contact.has_referrals ? [{ id: "indicado-por", title: "Indicado por", Section: ReferralSection }] : []),
  ];
  const followUps = { id: "follow-ups", title: "Follow-ups" };
  const deals = { id: "negocios", title: "Negócios" };
  const matching = { id: "imoveis-que-combinam", title: "Imóveis que combinam" };
  const properties = { id: "imoveis", title: "Imóveis" };
  const rentals = { id: "locacoes", title: "Locações" };
  const files = { id: "arquivos", title: "Arquivos" };
  const referrals = { id: "indicacoes", title: "Indicações feitas" };
  const referredProperties = { id: "imoveis-indicados", title: "Imóveis indicados" };
  const history = { id: "linha-do-tempo", title: "Linha do tempo" };
  const privacy = { id: "privacidade", title: "Dados e privacidade" };

  return (
    <AskErasureProvider brokerId={contact.origin?.owner_id ?? undefined} headingRef={titleRef}>
      <FollowUpProvider
        source={source}
        fixed={{ contact: { id: contactId, name: contact.name } }}
        PropertySearch={PropertySearch}
      >
        {hold && (
          <HoldNotice until={hold.until}>
            {hold.broker_name ? `${hold.broker_name}, que trouxe este cliente,` : "O corretor que trouxe este cliente"} saiu
            da imobiliária. Se o negócio não fechar até lá, o cliente é entregue ao corretor. Use os dados do cliente só
            para este negócio.
          </HoldNotice>
        )}
        <ArrivalCard contact={contact} onMerge={mergeFrom} />
        <ErasureNotices contactId={contactId} />
        <RepeatedNotice contact={contact} onMerge={mergeFrom} />
        {contact.whatsapp && (
          <div className="space-y-2">
            <p className="text-sm tabular-nums">{formatInternationalPhone(contact.whatsapp)}</p>
            <ReachLinks name={contact.name} phone={contact.whatsapp} />
          </div>
        )}
        <Actions contact={contact} />
        <SectionJump
          sections={[
            followUps,
            deals,
            history,
            ...(matchesCustomers ? [matching] : []),
            ...(showsProperties ? [properties] : []),
            ...(showsRentals ? [rentals] : []),
            ...(canSeeDocuments ? [files] : []),
            ...(contact.has_referrals ? [referrals] : []),
            ...(contact.has_referrals && readsProperties ? [referredProperties] : []),
            ...data,
            privacy,
          ]}
        />
        <RecordRows placesButton>
          <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_360px] lg:items-start">
            <div className="min-w-0 space-y-6">
              <OpenBlocks>
                <FollowUpsBlock {...followUps} place={{ contact_id: contactId }} />
                <DealsBlock {...deals} contactId={contactId} />
                <TimelineBlock {...history} contactId={contactId} timeline={timeline} />
              </OpenBlocks>
              <OpenAllButton />
              <RowGroup>
                {matchesCustomers && <MatchingProperties {...matching} contactId={contactId} />}
                {showsProperties && <PropertiesBlock {...properties} query={owned} hadFocusRef={propertiesHadFocus} />}
                {showsRentals && <RentalsBlock {...rentals} query={rented} hadFocusRef={rentalsHadFocus} />}
                {canSeeDocuments && <FilesBlock {...files} contactId={contactId} name={contact.name} />}
                {contact.has_referrals && <MadeReferralsBlock {...referrals} contactId={contactId} />}
                {contact.has_referrals && readsProperties && (
                  <ReferredPropertiesBlock {...referredProperties} contactId={contactId} />
                )}
              </RowGroup>
            </div>
            <div className="min-w-0">
              <RowGroup>
                {data.map(({ Section, ...section }) => (
                  <Section
                    key={section.id}
                    {...section}
                    contact={contact}
                    onMerge={PrivacyActions && canMerge ? setMergeWith : undefined}
                  />
                ))}
                <Privacy {...privacy} contact={contact}>
                  {PrivacyActions && canMerge && (
                    <PrivacyActions contact={contact} mergeWith={mergeWith} onMergeClosed={() => setMergeWith(undefined)} />
                  )}
                </Privacy>
              </RowGroup>
            </div>
          </div>
        </RecordRows>
      </FollowUpProvider>
    </AskErasureProvider>
  );
}

const isNotFound = (error: unknown) => error instanceof ApiError && error.status === 404;
const unsureRemoval = (error: Error) =>
  isUnconfirmed(error) ? maybeDone(error, "o cliente foi removido", "confira o cliente antes de repetir") : undefined;

function Privacy({
  contact,
  children,
  ...section
}: {
  id: string;
  title: string;
  contact: Contact;
  children: React.ReactNode;
}) {
  const router = useRouter();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const rows = useRows();
  const [failure, setFailure] = useState<Error>();
  const { reload, remove, forget } = useContactWrites();
  const isRemoved = useRef(false);
  const placeOf = useSheetPlace();
  const saidLate = useLateFailure(undefined, { name: "Remover cliente" });
  // The page keeps the customer until the list takes its place, and nothing after that: the history may come back here.
  const leave = useEffectEvent(() => {
    if (isRemoved.current) forget(contact.id);
  });
  useLayoutEffect(() => () => leave(), []);
  const canManage = useCanManagePrivacy();
  const { canRead: readsProperties } = usePropertyAccess();
  const { ofSomeoneElse } = useBroughtBySomeoneElse(contact.origin?.owner_id, canManage);

  async function confirmRemoval() {
    setFailure(undefined);
    let wasThere = true;
    try {
      await remove(contact.id);
    } catch (error) {
      if (!(error instanceof Error)) return;
      wasThere = false;
      if (!isNotFound(error)) {
        const isGone = isUnconfirmed(error) && (await reload(contact.id).then(() => false, isNotFound));
        if (!isGone) {
          if (!saidLate(error, unsureRemoval(error))) {
            setFailure(error);
            // A hidden alert takes no focus: the row opens together with it.
            rows?.toggle(section.id, true);
          }
          return;
        }
      }
    }
    isRemoved.current = true;
    if (wasThere) toast.success("Cliente removido.");
    else toast.warning(notFoundText("este cliente"), lastingNotice);
    // The page was already left: the address is of another one.
    if (placeOf() === "hidden") forget(contact.id);
    else router.replace("/clientes");
  }

  return (
    <RecordSection {...section} headingRef={headingRef}>
      {failure && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{unsureRemoval(failure) ?? failureText(failure)}</FormAlert>
        </div>
      )}
      {children}
      <ConfirmDialog
        trigger={
          <Button variant="outline" className="h-11 w-fit text-destructive md:h-9">
            Remover cliente
          </Button>
        }
        title={`Remover ${contact.name}?`}
        description={`O cadastro sai das listas, e ${canManage ? "dá para restaurar em Clientes removidos" : "só o titular e os administradores podem restaurar"}. Os follow-ups deste cliente saem da Agenda. Os dados continuam guardados. Quem tem ${readsProperties ? "negócios, imóveis" : "negócios"} ou arquivos não pode ser removido. ${
          canManage
            ? `Para apagar de vez, use ${ofSomeoneElse ? "Pedir para apagar" : "Anonimizar"}, aqui na ficha ou depois em Clientes removidos.`
            : "Só o titular e os administradores podem apagar de vez."
        }`}
        confirmLabel="Remover"
        onConfirm={() => void confirmRemoval()}
        headingRef={headingRef}
      />
    </RecordSection>
  );
}
