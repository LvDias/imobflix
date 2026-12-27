"use client";

import { cn } from "cn";
import { PackageOpen, SearchX, SlidersHorizontal, UserRoundPlus, Users } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { createParser, parseAsInteger, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useRef, useState } from "react";
import { z } from "zod";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
import { FormSheet } from "@/components/shared/form-sheet";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { useLabels } from "@/features/customers/shared/api/use-labels";
import { useIsInAgency, useOwnershipReviews } from "@/features/customers/shared/api/use-ownership";
import { useUnseenNotices } from "@/features/customers/shared/api/use-owner-notices";
import { useRequestsToAnswer } from "@/features/customers/shared/api/use-ownership-requests";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { profileLabels } from "@/features/customers/shared/components/contact-profiles";
import { useCanManagePrivacy, useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { sourceLabels } from "@/features/customers/shared/components/lead-sources";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { parseAsOption } from "@/features/customers/shared/components/option-parser";
import { searchRefusal, staysOutOfAddress, toContactQuery } from "@/features/customers/shared/components/private-search";
import { ResultMessage } from "@/features/customers/shared/components/result-message";
import { SearchField } from "@/features/customers/shared/components/search-field";
import { contactsPerPage, useContacts, type IdentityQuery } from "../api/use-contacts";
import { ContactList } from "./contact-list";
import { NewContactForm } from "./new-contact-form";

const address = {
  busca: createParser({
    parse: (value) => (staysOutOfAddress(value) ? null : value),
    serialize: String,
  }).withDefault(""),
  perfil: parseAsOption(profileLabels),
  etiqueta: createParser({
    parse: (value) => (z.guid().safeParse(value).success ? value : null),
    serialize: String,
  }),
  origem: parseAsOption(sourceLabels),
  chegada: parseAsStringLiteral(["pendentes"]),
  indicou: parseAsStringLiteral(["1"]),
  pagina: parseAsInteger.withDefault(1),
  novo: parseAsStringLiteral(["1"]),
};

function toIdentity(text: string): IdentityQuery | undefined {
  const query = toContactQuery(text);
  if ("document" in query) return query;
  if ("documentOrWhatsapp" in query) return { document_or_whatsapp: query.documentOrWhatsapp };
}

export function ContactsPage() {
  const router = useRouter();
  const [{ busca, perfil, etiqueta, origem, chegada, indicou, pagina, novo }, setAddress] = useQueryStates(address);
  const [hiddenSearch, setHiddenSearch] = useState("");
  const [hasReferrals, setHasReferrals] = useState(false);
  const [filtering, setFiltering] = useState(false);
  const canSeeDocuments = useCanSeeDocuments();
  const inAgency = useIsInAgency();
  const canManage = useCanManagePrivacy();
  const reviews = useOwnershipReviews(1, inAgency && canManage);
  const toAnswer = useRequestsToAnswer().data?.meta.total ?? 0;
  const unseen = useUnseenNotices().data?.meta.total ?? 0;
  const hasProperties = usePropertyAccess().canRead;
  const toReview = reviews.data?.meta.total ?? 0;
  const searchRef = useRef<HTMLInputElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const newRef = useRef<HTMLButtonElement>(null);
  const openerRef = useRef<HTMLElement>(null);
  const filtersRef = useRef<HTMLButtonElement>(null);

  const search = hiddenSearch || busca;
  const identity = toIdentity(search);
  const refused = searchRefusal(search, canSeeDocuments);
  const page = Math.max(1, pagina);
  const { data: labels } = useLabels();
  const label = labels && !labels.some(({ id }) => id === etiqueta) ? null : etiqueta;
  const query = useContacts({
    filters: {
      text: search || undefined,
      profile: perfil ?? undefined,
      label_id: label ?? undefined,
      source: origem ?? undefined,
      arrival: chegada ? "pending" : undefined,
      referrals: indicou ? "made" : undefined,
    },
    identity,
    page,
    keepInMemory: !hiddenSearch,
    enabled: !refused,
  });
  // Only the list tells it, not the search by CPF or CNPJ.
  if (query.data && !identity && !query.isPlaceholderData && Boolean(query.data.has_referrals) !== hasReferrals) {
    setHasReferrals(!hasReferrals);
  }
  const chosen = [perfil, label, origem, chegada, hasReferrals && indicou].filter(Boolean).length;
  const filtered = search !== "" || chosen > 0;
  // The empty answer of the earlier filters says nothing about these.
  const awaited = query.isPlaceholderData && query.data?.meta.total === 0;
  const total = awaited ? undefined : query.data?.meta.total;
  const onlyArrived = chegada !== null && chosen === 1 && !search;
  const allChecked = "Você já avisou e conferiu todos.";
  const totalPages = Math.max(1, Math.ceil((total ?? 0) / contactsPerPage));

  function applySearch(text: string) {
    const hidden = staysOutOfAddress(text);
    setHiddenSearch(hidden ? text : "");
    void setAddress({ busca: hidden ? null : text || null, pagina: null });
  }

  function clear() {
    setHiddenSearch("");
    void setAddress({
      busca: null,
      perfil: null,
      etiqueta: null,
      origem: null,
      chegada: null,
      indicou: null,
      pagina: null,
    });
    searchRef.current?.focus();
  }

  function goTo(next: number) {
    void setAddress({ pagina: next === 1 ? null : next }, { history: "push" });
    headingRef.current?.focus();
  }

  function openNew(event: React.MouseEvent<HTMLButtonElement>) {
    openerRef.current = event.currentTarget;
    void setAddress({ novo: "1" });
  }

  async function goToRecord(id: string) {
    await setAddress({ novo: null });
    router.push(`/clientes/${id}`);
  }

  const filters = (
    <>
      <FormField label="Perfil">
        {(control) => (
          <NativeSelect
            {...control}
            value={perfil ? address.perfil.serialize(perfil) : ""}
            onChange={(event) =>
              void setAddress({ perfil: address.perfil.parse(event.target.value), pagina: null })
            }
          >
            <NativeSelectOption value="">Todos</NativeSelectOption>
            <Options labels={profileLabels} serialize={address.perfil.serialize} />
          </NativeSelect>
        )}
      </FormField>
      <FormField label="Etiqueta">
        {(control) => (
          <NativeSelect
            {...control}
            value={label ?? ""}
            onChange={(event) => void setAddress({ etiqueta: event.target.value || null, pagina: null })}
          >
            <NativeSelectOption value="">Todas</NativeSelectOption>
            {label && !labels && <NativeSelectOption value={label}>Etiqueta escolhida</NativeSelectOption>}
            {labels?.map(({ id, name }) => (
              <NativeSelectOption key={id} value={id}>
                {name}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      <FormField label="Origem">
        {(control) => (
          <NativeSelect
            {...control}
            value={origem ? address.origem.serialize(origem) : ""}
            onChange={(event) =>
              void setAddress({ origem: address.origem.parse(event.target.value), pagina: null })
            }
          >
            <NativeSelectOption value="">Todas</NativeSelectOption>
            <Options labels={sourceLabels} serialize={address.origem.serialize} />
          </NativeSelect>
        )}
      </FormField>
      {hasReferrals && (
        <FormField label="Indicações">
          {(control) => (
            <NativeSelect
              {...control}
              value={indicou ?? ""}
              onChange={(event) =>
                void setAddress({ indicou: address.indicou.parse(event.target.value), pagina: null })
              }
            >
              <NativeSelectOption value="">Todos</NativeSelectOption>
              <NativeSelectOption value="1">Quem indicou alguém</NativeSelectOption>
            </NativeSelect>
          )}
        </FormField>
      )}
    </>
  );

  return (
    <div className="space-y-6">
      <PageHeader
        title="Clientes"
        actions={
          <div className="flex flex-col gap-2 md:flex-row">
            <Button ref={newRef} className="h-11 md:h-9" onClick={openNew}>
              <UserRoundPlus aria-hidden />
              Novo cliente
            </Button>
            {toReview > 0 && (
              <Button asChild variant="outline" className="h-11 md:h-9">
                <Link href="/clientes/revisar">Revisar quem trouxe ({toReview})</Link>
              </Button>
            )}
            {inAgency && (
              <div className="flex flex-wrap gap-2 *:flex-1 md:*:flex-none">
                <Button asChild variant="outline" className="h-11 md:h-9">
                  <Link
                    href="/clientes/pedidos"
                    aria-label={`Pedidos sobre quem trouxe${toAnswer > 0 ? `, ${toAnswer} para responder` : ""}`}
                  >
                    Pedidos{toAnswer > 0 && ` (${toAnswer})`}
                  </Link>
                </Button>
                <Button asChild variant="outline" className="h-11 md:h-9">
                  <Link
                    href="/clientes/avisos"
                    aria-label={`Avisos${hasProperties ? "" : " sobre os seus clientes"}${unseen > 0 ? `, ${unseen} ${unseen === 1 ? "novo" : "novos"}` : ""}`}
                  >
                    Avisos{unseen > 0 && ` (${unseen})`}
                  </Link>
                </Button>
              </div>
            )}
          </div>
        }
      />
      <div className="space-y-2">
        <div
          className={cn(
            "grid items-end gap-3",
            hasReferrals ? "lg:grid-cols-4" : "lg:grid-cols-3 xl:grid-cols-[2fr_1fr_1fr_1fr]",
          )}
        >
          <div className={hasReferrals ? "lg:col-span-4" : "lg:col-span-3 xl:col-span-1"}>
            <SearchField
              ref={searchRef}
              label={
                canSeeDocuments
                  ? "Buscar por nome, WhatsApp, e-mail ou CPF/CNPJ"
                  : "Buscar por nome, WhatsApp ou e-mail"
              }
              search={search}
              onSearch={applySearch}
            >
              <Button
                ref={filtersRef}
                variant="outline"
                className="h-11 md:h-9 lg:hidden"
                onClick={() => setFiltering(true)}
              >
                <SlidersHorizontal aria-hidden />
                {chosen > 0 ? `Filtros (${chosen})` : "Filtros"}
              </Button>
            </SearchField>
          </div>
          <div className="hidden lg:contents">{filters}</div>
        </div>
        <p role="status" className="text-sm text-muted-foreground empty:sr-only">
          {refused}
          {identity && !refused && chosen > 0 && "A busca por CPF ou CNPJ não usa os filtros."}
        </p>
      </div>
      {chegada && (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <p className="text-sm font-semibold">Clientes que chegaram</p>
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={() => {
              void setAddress({ chegada: null, pagina: null });
              // This button goes away.
              searchRef.current?.focus();
            }}
          >
            Ver todos os clientes
          </Button>
        </div>
      )}
      <ResultMessage
        scope={`${search} ${perfil} ${label} ${origem} ${chegada} ${indicou}`}
        text={
          total === undefined || query.isPlaceholderData || refused || filtering
            ? undefined
            : total === 0
              ? onlyArrived
                ? allChecked
                : "Nenhum cliente encontrado."
              : `${total} ${total === 1 ? "cliente encontrado" : "clientes encontrados"}.`
        }
      />
      {!refused && (
        <section className="space-y-4">
          <h2 ref={headingRef} tabIndex={-1} className="sr-only">
            Lista de clientes
          </h2>
          {query.isLoadingError && (
            <ErrorState
              description="Não foi possível carregar seus clientes."
              retrying={query.isFetching}
              onRetry={() => {
                headingRef.current?.focus();
                void query.refetch();
              }}
            />
          )}
          {query.isRefetchError && (
            <LoadFailure
              retrying={query.isFetching}
              onRetry={() => {
                headingRef.current?.focus();
                void query.refetch();
              }}
            >
              Não foi possível atualizar seus clientes.
            </LoadFailure>
          )}
          {(query.isPending || awaited) && <LoadingRows rows={10} />}
          {query.data && total === 0 && !filtered && (
            <EmptyState
              icon={Users}
              title="Nenhum cliente ainda"
              description="Cadastre com nome e WhatsApp. O resto pode vir depois."
              action={
                <Button variant="outline" className="h-11 md:h-9" onClick={openNew}>
                  Novo cliente
                </Button>
              }
            />
          )}
          {query.data && total === 0 && onlyArrived && <EmptyState icon={PackageOpen} title={allChecked} />}
          {query.data && total === 0 && filtered && !onlyArrived && (
            <EmptyState
              icon={SearchX}
              title="Nada encontrado com estes filtros"
              description="Confira a busca ou tire algum filtro."
              action={
                <Button variant="outline" className="h-11 md:h-9" onClick={clear}>
                  Limpar filtros
                </Button>
              }
            />
          )}
          {query.data && query.data.data.length === 0 && total !== undefined && total > 0 && (
            <EmptyState
              icon={Users}
              title="Esta página não existe"
              description="A lista tem menos páginas do que o endereço pede."
              action={
                <Button variant="outline" className="h-11 md:h-9" onClick={() => goTo(1)}>
                  Ir para a primeira página
                </Button>
              }
            />
          )}
          {query.data && total !== undefined && query.data.data.length > 0 && (
            <div
              aria-busy={query.isPlaceholderData}
              className={cn("space-y-4 transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}
            >
              <ContactList
                contacts={query.data.data}
                caption={`Clientes, página ${page} de ${totalPages}`}
                arrived={Boolean(chegada) && !identity && !query.isPlaceholderData}
              />
              {total > contactsPerPage && (
                <Pagination page={page} totalPages={totalPages} total={total} onPageChange={goTo} />
              )}
            </div>
          )}
        </section>
      )}
      {canManage && (
        <Link
          href="/clientes/removidos"
          className="inline-flex min-h-11 items-center text-sm text-primary underline"
        >
          Clientes removidos
        </Link>
      )}
      <FormSheet
        title="Novo cliente"
        open={novo !== null}
        onOpenChange={() => void setAddress({ novo: null })}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const opener = openerRef.current?.isConnected ? openerRef.current : newRef.current;
          opener?.focus();
        }}
      >
        <NewContactForm
          onCreated={(id) => void goToRecord(id)}
          onClose={() => void setAddress({ novo: null })}
          onUse={(id) => void goToRecord(id)}
        />
      </FormSheet>
      <FormSheet
        title="Filtros"
        open={filtering}
        onOpenChange={setFiltering}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          filtersRef.current?.focus();
        }}
      >
        {filters}
        <div className="flex flex-col gap-2">
          <Button className="h-11" onClick={() => setFiltering(false)}>
            Ver resultados
          </Button>
          <Button
            variant="outline"
            className="h-11"
            onClick={() => {
              void setAddress({ perfil: null, etiqueta: null, origem: null, chegada: null, indicou: null, pagina: null });
              setFiltering(false);
            }}
          >
            Limpar filtros
          </Button>
        </div>
      </FormSheet>
    </div>
  );
}

function Options<Option extends string>({
  labels,
  serialize,
}: {
  labels: Record<Option, string>;
  serialize: (option: Option) => string;
}) {
  return (Object.keys(labels) as Option[]).map((option) => (
    <NativeSelectOption key={option} value={serialize(option)}>
      {labels[option]}
    </NativeSelectOption>
  ));
}
