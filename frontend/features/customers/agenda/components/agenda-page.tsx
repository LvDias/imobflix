"use client";

import { cn } from "cn";
import Link from "next/link";
import { createParser, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useRef } from "react";
import { ErrorState } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { useAllMembers } from "@/features/customers/shared/api/use-members";
import { FollowUpProvider, NewFollowUpButton } from "@/features/customers/shared/components/follow-ups";
import { isInAgency, useCurrentUser } from "@/lib/session";
import { useBirthdays, useFollowUpsUntilToday, useNextFollowUps, useUnassignedCount } from "../api/use-agenda";
import { BirthdaysView } from "./birthdays-view";
import { FollowUpsView } from "./follow-ups-view";
import { ResultMessage } from "@/features/customers/shared/components/result-message";

const mine = "meus";
const everyone = "todos";
const unassigned = "sem-responsavel";

const assignees = new Map([
  [mine, "me"],
  [everyone, undefined],
  [unassigned, "nobody"],
]);

const personParser = createParser({
  parse: (value) => (assignees.has(value) || /^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i.test(value) ? value : null),
  serialize: String,
}).withDefault(mine);

const address = { ver: parseAsStringLiteral(["aniversarios"]), responsavel: personParser };

function resultText(count: number, one: string, many: string) {
  return count === 0 ? `Nenhum ${one}.` : `${count} ${count === 1 ? one : many}.`;
}

export function AgendaPage() {
  const { data: user } = useCurrentUser();
  if (user?.workspace?.permissions.includes("customer:read")) {
    return <Agenda managesOthers={user.workspace.permissions.includes("customer:manage")} inAgency={isInAgency(user)} />;
  }
  return (
    <div className="space-y-6">
      <PageHeader title="Agenda" />
      <ErrorState {...pageForbidden} />
    </div>
  );
}

function Agenda({ managesOthers, inAgency }: { managesOthers: boolean; inAgency: boolean }) {
  const [{ ver, responsavel }, setAddress] = useQueryStates(address);
  const { data: members } = useAllMembers();
  const { data: left = 0 } = useUnassignedCount(managesOthers);
  const personRef = useRef<HTMLSelectElement>(null);
  const source = useFollowUpSource();

  const others = members?.filter(({ is_current_user }) => !is_current_user);
  const known =
    responsavel === everyone ||
    (responsavel === unassigned ? managesOthers : !others || others.some(({ id }) => id === responsavel));
  const person = known ? responsavel : mine;
  const assignee = assignees.has(person) ? assignees.get(person) : person;

  const showsBirthdays = ver === "aniversarios";
  const untilToday = useFollowUpsUntilToday(assignee, !showsBirthdays);
  const next = useNextFollowUps(assignee, !showsBirthdays);
  const birthdays = useBirthdays(showsBirthdays);
  const followUps = untilToday.data && next.data && untilToday.data.length + next.data.total;
  const result = showsBirthdays
    ? birthdays.data && resultText(birthdays.data.length, "aniversário", "aniversários")
    : followUps === undefined
      ? undefined
      : resultText(followUps, "follow-up", "follow-ups");

  const choose = (value: string) => void setAddress({ responsavel: value });

  return (
    <FollowUpProvider source={source}>
      <div className="max-w-3xl space-y-6">
        <PageHeader title="Agenda" actions={<NewFollowUpButton />} />
        <nav aria-label="Agenda" className="flex border-b">
          <ViewLink href={{ pathname: "/agenda", query: person === mine ? {} : { responsavel: person } }} active={!showsBirthdays}>
            Follow-ups
          </ViewLink>
          <ViewLink
            href={{
              pathname: "/agenda",
              query: { ver: "aniversarios", ...(person !== mine && { responsavel: person }) },
            }}
            active={showsBirthdays}
          >
            Aniversários
          </ViewLink>
        </nav>
        <ResultMessage scope={`${ver} ${person}`} text={result} />
        {showsBirthdays ? (
          <BirthdaysView query={birthdays} />
        ) : (
          <>
            <div className="md:max-w-xs">
              <FormField label="De quem">
                {(control) => (
                  <NativeSelect
                    {...control}
                    ref={personRef}
                    value={person}
                    onChange={(event) => choose(event.currentTarget.value)}
                  >
                    <NativeSelectOption value={mine}>Meus</NativeSelectOption>
                    {others?.map(({ id, name }) => (
                      <NativeSelectOption key={id} value={id}>
                        {name}
                      </NativeSelectOption>
                    ))}
                    <NativeSelectOption value={everyone}>Todos</NativeSelectOption>
                    {managesOthers && (
                      <NativeSelectOption value={unassigned}>
                        {left > 0 ? `Sem responsável (${left})` : "Sem responsável"}
                      </NativeSelectOption>
                    )}
                  </NativeSelect>
                )}
              </FormField>
            </div>
            <FollowUpsView
              untilToday={untilToday}
              next={next}
              filtered={person !== mine && person !== everyone}
              unassigned={person === unassigned}
              inAgency={inAgency}
              onShowMine={() => {
                choose(mine);
                personRef.current?.focus();
              }}
            />
          </>
        )}
      </div>
    </FollowUpProvider>
  );
}

function ViewLink({ active, ...props }: React.ComponentProps<typeof Link> & { active: boolean }) {
  return (
    <Link
      {...props}
      scroll={false}
      aria-current={active ? "page" : undefined}
      className={cn(
        "relative flex h-11 items-center px-3 text-sm whitespace-nowrap rounded-t-md hover:bg-accent hover:text-accent-foreground",
        active &&
          "font-semibold after:absolute after:inset-x-0 after:bottom-0 after:h-[3px] after:rounded-t-full after:bg-primary",
      )}
    />
  );
}
