"use client";

import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { ActivitySheet } from "@/features/customers/shared/components/activity-sheet";
import { FollowUpsBlock } from "@/features/customers/shared/components/follow-ups-block";
import { FollowUpProvider } from "@/features/customers/shared/components/follow-ups";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { RecordSection, SectionJump } from "@/features/customers/shared/components/record-section";
import { ApiError } from "@/lib/api/client";
import { useContact, useContactWrites, type Contact } from "../api/use-contacts";
import { useContactTimeline } from "../api/use-record";
import { ContactTags } from "./contact-tags";
import { AddressSection, ContactSection, DocumentsSection, PersonalSection, ProfileSection } from "./data-sections";
import { FilesBlock } from "./files-block";
import { DealsBlock, newDealPath, TimelineBlock } from "./record-lists";

export function ContactPage({ id }: { id: string }) {
  const query = useContact(id);
  const gone = query.error instanceof ApiError && query.error.status === 404;
  const contact = gone ? undefined : query.data;
  return (
    <div className="space-y-6">
      <PageHeader
        title={gone ? "Não encontramos este cliente" : (contact?.name ?? "Cliente")}
        description={gone ? "Ele pode ter sido removido ou unido a outro cadastro." : undefined}
        before={
          <Link
            href="/clientes"
            className="inline-flex h-11 items-center gap-1 rounded-md text-sm text-primary hover:underline md:h-auto"
          >
            <ArrowLeft className="size-4" aria-hidden />
            Clientes
          </Link>
        }
        details={contact && <ContactTags profiles={contact.profiles} labels={contact.labels} />}
        actions={contact && <Actions contact={contact} />}
      />
      {gone && (
        <Button asChild className="h-11 md:h-9">
          <Link href="/clientes">Ver clientes</Link>
        </Button>
      )}
      {!contact && !gone && query.isError && (
        <ErrorState
          description="Não foi possível carregar este cliente."
          retrying={query.isFetching}
          onRetry={() => {
            document.querySelector("h1")?.focus();
            void query.refetch();
          }}
        />
      )}
      {!contact && query.isPending && <LoadingRows rows={8} />}
      {contact && <Record contact={contact} />}
    </div>
  );
}

function Actions({ contact }: { contact: Contact }) {
  const { register } = useContactTimeline(contact.id);
  const [open, setOpen] = useState(false);
  return (
    <div className="flex flex-wrap gap-2 md:flex-nowrap">
      <Button asChild className="h-11 md:h-9">
        <Link href={newDealPath(contact.id)}>Novo negócio</Link>
      </Button>
      <ActivitySheet
        trigger={
          <Button variant="outline" className="h-11 md:h-9">
            Registrar contato
          </Button>
        }
        open={open}
        onOpenChange={setOpen}
        onSave={register}
      />
    </div>
  );
}

function Record({ contact }: { contact: Contact }) {
  const source = useFollowUpSource();
  const timeline = useContactTimeline(contact.id);
  const canSeeDocuments = useCanSeeDocuments();
  const contactId = contact.id;

  useEffect(() => {
    document.getElementById(window.location.hash.slice(1))?.focus();
  }, []);

  const data = [
    { id: "contato", title: "Contato", Section: ContactSection },
    { id: "documentos", title: "Documentos pessoais", Section: DocumentsSection },
    ...(contact.contact_type === "company"
      ? []
      : [{ id: "sobre", title: "Sobre a pessoa", Section: PersonalSection }]),
    { id: "endereco", title: "Endereço", Section: AddressSection },
    { id: "perfil", title: "Perfil e origem", Section: ProfileSection },
  ];
  const followUps = { id: "follow-ups", title: "Follow-ups" };
  const deals = { id: "negocios", title: "Negócios" };
  const files = { id: "arquivos", title: "Arquivos" };
  const history = { id: "linha-do-tempo", title: "Linha do tempo" };
  const privacy = { id: "privacidade", title: "Dados e privacidade" };

  return (
    <FollowUpProvider source={source} fixed={{ contact: { id: contactId, name: contact.name } }}>
      <SectionJump sections={[...data, followUps, deals, ...(canSeeDocuments ? [files] : []), history, privacy]} />
      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_360px] lg:grid-rows-[auto_auto_1fr] lg:items-start">
        <div className="min-w-0 space-y-6">
          {data.map(({ Section, ...section }) => (
            <Section key={section.id} {...section} contact={contact} />
          ))}
        </div>
        <div className="min-w-0 space-y-6 lg:col-start-2 lg:row-span-3 lg:row-start-1">
          <FollowUpsBlock {...followUps} place={{ contact_id: contactId }} />
          <DealsBlock {...deals} contactId={contactId} />
          {canSeeDocuments && <FilesBlock {...files} contactId={contactId} />}
        </div>
        <div className="min-w-0 lg:col-start-1">
          <TimelineBlock {...history} timeline={timeline} />
        </div>
        <div className="min-w-0 lg:col-start-1">
          <Privacy {...privacy} contact={contact} />
        </div>
      </div>
    </FollowUpProvider>
  );
}

function Privacy({ contact, ...section }: { id: string; title: string; contact: Contact }) {
  const router = useRouter();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [failure, setFailure] = useState<Error>();
  const { remove } = useContactWrites();

  async function confirmRemoval() {
    setFailure(undefined);
    try {
      await remove(contact.id);
    } catch (error) {
      if (!(error instanceof ApiError && error.status === 404)) {
        if (error instanceof Error) setFailure(error);
        return;
      }
    }
    toast.success("Cliente removido.");
    router.replace("/clientes");
  }

  return (
    <RecordSection {...section} headingRef={headingRef}>
      {failure && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>
            {failure instanceof ApiError && failure.status === 409
              ? "Este cliente tem negócios ou arquivos e não pode ser removido."
              : failureText(failure)}
          </FormAlert>
        </div>
      )}
      <ConfirmDialog
        trigger={
          <Button variant="outline" className="h-11 w-fit text-destructive md:h-9">
            Remover cliente
          </Button>
        }
        title={`Remover ${contact.name}?`}
        description="O cadastro sai das listas."
        confirmLabel="Remover"
        onConfirm={() => void confirmRemoval()}
        headingRef={headingRef}
      />
    </RecordSection>
  );
}
