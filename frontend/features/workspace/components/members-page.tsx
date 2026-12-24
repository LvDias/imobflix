"use client";

import { Users } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";
import { Delayed } from "@/components/shared/delayed";
import { EmptyState } from "@/components/shared/empty-state";
import { PageHeader } from "@/components/shared/page-header";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { Skeleton } from "@/components/ui/skeleton";
import { useCurrentUser } from "@/lib/session";
import { useInvitations, useMembers } from "../api/use-people";
import { AgencyRuleSection } from "./agency-rule-section";
import { InvitationList } from "./invitation-list";
import { InviteSheet } from "./invite-sheet";
import { MemberList } from "./member-list";
import { PeopleSection, usePage } from "./people-section";
import type { Role } from "./roles";

export function MembersPage() {
  const user = useCurrentUser().data;
  const workspace = user?.workspace;
  const kind = user?.workspaces?.find(({ id }) => id === workspace?.id)?.kind ?? "individual";
  const canManage = Boolean(workspace?.permissions.includes("member:write"));
  const isOwner = workspace?.role === "owner";
  const page = usePage("pagina");
  const members = useMembers(page[0]);
  const headingRef = useRef<HTMLHeadingElement>(null);

  return (
    <div className="space-y-6">
      <PageHeader
        title="Membros"
        description={
          kind === "agency"
            ? "Sua equipe e o que cada pessoa pode fazer."
            : "Quem ajuda você e o que cada pessoa pode fazer."
        }
        before={<SettingsBackLink />}
        actions={canManage && <InviteSheet kind={kind} isOwner={isOwner} />}
      />
      {kind === "agency" && workspace && (
        <AgencyRuleSection role={workspace.role as Role} hasTeam={(members.data?.meta.total ?? 0) > 1} />
      )}
      <PeopleSection
        title="Pessoas na conta"
        headingRef={headingRef}
        query={members}
        page={page}
        skeleton={<MembersSkeleton />}
      >
        {(rows, caption) => (
          <>
            <MemberList
              members={rows}
              caption={caption}
              canManage={canManage}
              kind={kind}
              isOwner={isOwner}
              headingRef={headingRef}
            />
            {canManage && members.data?.meta.total === 1 && (
              <EmptyState
                icon={Users}
                title="Só você por aqui"
                description={
                  kind === "agency"
                    ? "Convide os corretores da sua equipe."
                    : "Se alguém ajuda você no dia a dia ou nas finanças, convide para a conta."
                }
                action={<InviteSheet kind={kind} isOwner={isOwner} />}
              />
            )}
          </>
        )}
      </PeopleSection>
      {canManage && kind === "agency" && (
        <Link
          href="/configuracoes/membros/saidas"
          className="inline-flex min-h-11 items-center text-sm text-primary underline md:min-h-0"
        >
          Quem saiu
        </Link>
      )}
      {canManage && <PendingInvitations isOwner={isOwner} membersHeadingRef={headingRef} />}
    </div>
  );
}

function PendingInvitations({
  isOwner,
  membersHeadingRef,
}: {
  isOwner: boolean;
  membersHeadingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const page = usePage("convites");
  const invitations = useInvitations(page[0]);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const total = invitations.data?.meta.total ?? 0;

  if (total === 0 && !invitations.error) return null;
  return (
    <PeopleSection title="Convites pendentes" headingRef={headingRef} query={invitations} page={page}>
      {(rows, caption) => (
        <InvitationList
          invitations={rows}
          caption={caption}
          isOwner={isOwner}
          headingRef={headingRef}
          onGone={() => (total > 1 ? headingRef : membersHeadingRef).current?.focus()}
        />
      )}
    </PeopleSection>
  );
}

function MembersSkeleton() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-3">
        <span className="sr-only">Carregando pessoas…</span>
        {Array.from({ length: 5 }, (_, i) => (
          <Skeleton key={i} className="h-28 w-full md:h-13" />
        ))}
      </div>
    </Delayed>
  );
}
