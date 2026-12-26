"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { FormProvider, useForm } from "react-hook-form";
import { businessDate } from "@/components/shared/business-date";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { ActivitySheet } from "@/features/customers/shared/components/activity-sheet";
import { AddressFields } from "@/features/customers/shared/components/address-fields";
import { ContactSearch, type FoundContact } from "@/features/customers/shared/components/contact-search";
import { toInstant } from "@/features/customers/shared/components/dates";
import { DocumentUpload, documentKindLabels } from "@/features/customers/shared/components/document-upload";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import {
  FollowUpProvider,
  NewFollowUpButton,
  type FollowUp,
  type FollowUpSource,
} from "@/features/customers/shared/components/follow-ups";
import { RgField, RgIssuerField, TaxDocumentField } from "@/features/customers/shared/components/identity-fields";
import { labelColors, type CustomerLabel, type LabelColor } from "@/features/customers/shared/components/label-badge";
import { LabelPicker } from "@/features/customers/shared/components/label-picker";
import { MemberPicker } from "@/features/customers/shared/components/member-picker";
import { PossibleMatches } from "@/features/customers/shared/components/possible-matches";
import { Timeline, type TimelineEntry } from "@/features/customers/shared/components/timeline";
import { addressSchema, documentSchema, rgIssuerSchema, rgSchema } from "@/features/customers/shared/schemas/identity";

const people: FoundContact[] = [
  { id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", profiles: ["buyer"] },
  { id: "caio", name: "Caio Exemplo de Nome Bastante Comprido", whatsapp: "+351912345678", profiles: [] },
];

const colors = Object.keys(labelColors) as LabelColor[];
const labels: CustomerLabel[] = colors.map((color) => ({
  id: color,
  color,
  name: color === "red" ? "Etiqueta com quarenta caracteres ao todo" : `Etiqueta ${labelColors[color].name}`,
}));

const contact = { id: "bia", name: "Bia Inventada" };
const deal = { id: "negocio", property_title: "Apartamento Exemplo" };
const firstFollowUps: FollowUp[] = [
  {
    id: "ligar",
    action: "Ligar para confirmar a visita",
    due_on: businessDate(-1),
    contact,
    deal,
    assignee: { id: "membro-caio", name: "Caio Teste" },
  },
  { id: "enviar", action: "Enviar a planta", due_on: businessDate(1), due_time: "14:00", contact, assignee: null },
];

const daysAgo = (days: number) => toInstant(businessDate(-days), "14:05");
const firstEntries: TimelineEntry[] = [
  {
    id: "etapa",
    type: "history",
    occurred_at: daysAgo(1),
    author: "Ana Exemplo",
    change: { kind: "stage_changed", from: "Visita", to: "Proposta" },
  },
  {
    id: "nota",
    type: "record",
    version: 1,
    kind: "note",
    occurred_at: daysAgo(2),
    author: "Ana Exemplo",
    text: "Gosta de varanda.\nPrefere andar alto.",
    can_edit: true,
    deal,
  },
  {
    id: "site",
    type: "site_form",
    occurred_at: daysAgo(3),
    form_name: "Página inicial",
    text: "Quero saber mais.",
    deal,
  },
];
const olderEntries: TimelineEntry[] = [
  { id: "ligacao", type: "record", version: 1, kind: "call", occurred_at: daysAgo(9), author: "Caio Teste", can_edit: false },
];

export function CustomersGallery() {
  return (
    <div className="space-y-10">
      <PageHeader title="Componentes de clientes" description="Só existe na compilação dos testes." />
      <Search />
      <Pickers />
      <FollowUps />
      <History />
      <Identity />
      <Upload />
    </div>
  );
}

function Search() {
  const [matching, setMatching] = useState(false);
  return (
    <section className="space-y-4">
      <ContactSearch
        search={async (query) =>
          "text" in query ? people.filter(({ name }) => name.toLowerCase().includes(query.text.toLowerCase())) : []
        }
        participantIds={["caio"]}
        onPick={() => {}}
        onCreate={() => {}}
      />
      <Button variant="outline" className="h-11" onClick={() => setMatching(true)}>
        Simular repetido
      </Button>
      {matching && (
        <PossibleMatches
          pending={false}
          matches={people.map((person) => ({ ...person, email: "pessoa@exemplo.com", reasons: ["whatsapp", "name"] }))}
          onUse={() => setMatching(false)}
          onCreateAnyway={() => setMatching(false)}
        />
      )}
    </section>
  );
}

function Pickers() {
  const [chosen, setChosen] = useState(["red"]);
  const [members, setMembers] = useState<string[]>([]);
  return (
    <section className="space-y-6">
      <LabelPicker
        query={{ data: labels, isFetching: false, isLoadingError: false, refetch: () => new Promise(() => {}) }}
        value={chosen}
        onChange={setChosen}
      />
      <MemberPicker several legend="Responsáveis" value={members} onChange={setMembers} />
    </section>
  );
}

function FollowUps() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [followUps, setFollowUps] = useState(firstFollowUps);
  const drop = async (id: string) => setFollowUps((shown) => shown.filter((followUp) => followUp.id !== id));
  const source: FollowUpSource = {
    searchContacts: async () => people,
    openDeals: async () => [deal],
    create: async () => {},
    update: async () => {},
    complete: drop,
    remove: ({ id }) => drop(id),
    reload: async () => {},
  };
  return (
    <FollowUpProvider source={source}>
      <section className="space-y-3">
        <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
          Follow-ups
        </h2>
        <NewFollowUpButton />
        <ul className="divide-y">
          {followUps.map((followUp) => (
            <FollowUpItem key={followUp.id} followUp={followUp} headingRef={headingRef} />
          ))}
        </ul>
      </section>
    </FollowUpProvider>
  );
}

function History() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [entries, setEntries] = useState(firstEntries);
  const [open, setOpen] = useState(false);
  return (
    <section className="space-y-4">
      <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        Linha do tempo
      </h2>
      <ActivitySheet
        trigger={
          <Button variant="outline" className="h-11">
            Registrar contato
          </Button>
        }
        open={open}
        onOpenChange={setOpen}
        onSave={async () => {}}
      />
      <Timeline
        place="contact"
        entries={entries}
        headingRef={headingRef}
        query={{
          isLoadingError: false,
          isFetching: false,
          isFetchingNextPage: false,
          isFetchNextPageError: false,
          hasNextPage: !entries.some(({ id }) => id === "ligacao"),
          refetch: () => new Promise(() => {}),
          fetchNextPage: async () => {
            setEntries((shown) => [...shown, ...olderEntries]);
            return {} as never;
          },
        }}
        onSave={async () => {}}
        onRemove={async (id) => setEntries((shown) => shown.filter((entry) => entry.id !== id))}
      />
    </section>
  );
}

const personSchema = addressSchema.extend({
  document: documentSchema("cpf"),
  rg: rgSchema,
  rg_issuer: rgIssuerSchema,
});

function Identity() {
  const form = useForm({
    resolver: zodResolver(personSchema),
    defaultValues: {
      document: null,
      rg: "",
      rg_issuer: "",
      zip_code: "",
      street: "",
      number: "",
      complement: "",
      district: "",
      city: "",
      state: "",
    },
  });
  return (
    <FormProvider {...form}>
      <form noValidate className="space-y-6" onSubmit={form.handleSubmit(() => {})}>
        <TaxDocumentField
          documentType="cpf"
          recordId="bia"
          saved={{ type: "cpf", ending: "25" }}
          reveal={async () => "52998224725"}
        />
        <RgField recordId="bia" saved={null} reveal={async () => ""} />
        <RgIssuerField />
        <AddressFields />
        <Button type="submit" className="h-11">Conferir dados</Button>
      </form>
    </FormProvider>
  );
}

function Upload() {
  return (
    <DocumentUpload
        kinds={documentKindLabels}
      savedCount={0}
      upload={(_document, { onProgress, signal }) => {
        onProgress(0.4);
        return new Promise((_resolve, reject) => signal.addEventListener("abort", () => reject(signal.reason)));
      }}
    />
  );
}
