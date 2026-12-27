"use client";

import { createParser, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useRef, useState } from "react";
import { cn } from "cn";
import { ErrorState } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
import { pageForbidden } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { useFollowUpSource } from "@/features/customers/shared/api/use-follow-up-source";
import { useAllMembers } from "@/features/customers/shared/api/use-members";
import { FollowUpProvider, NewFollowUpButton, NewVisitButton } from "@/features/customers/shared/components/follow-ups";
import type { PropertySlots } from "@/features/customers/shared/components/property-slots";
import { isInAgency, useCurrentUser } from "@/lib/session";
import {
  useBirthdays,
  useLateFollowUps,
  useNextFollowUps,
  useTodayFollowUps,
  useUnassignedCount,
} from "../api/use-agenda";
import { BirthdaysView } from "./birthdays-view";
import { CalendarView } from "./calendar-view";
import { FollowUpsView } from "./follow-ups-view";
import { SoundReminders } from "./sound-reminders";
import { ResultMessage } from "@/features/customers/shared/components/result-message";
import { ViewLink } from "@/components/shared/view-link";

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

const address = { ver: parseAsStringLiteral(["follow-ups", "aniversarios"]), responsavel: personParser };

function resultText(count: number, one: string, many: string) {
  return count === 0 ? `Nenhum ${one}.` : `${count} ${count === 1 ? one : many}.`;
}

export function AgendaPage({ PropertySearch }: { PropertySearch?: PropertySlots["Search"] }) {
  const { data: user } = useCurrentUser();
  if (user?.workspace?.permissions.includes("customer:read")) {
    return (
      <Agenda
        managesOthers={user.workspace.permissions.includes("customer:manage")}
        inAgency={isInAgency(user)}
        PropertySearch={PropertySearch}
      />
    );
  }
  return (
    <div className="space-y-6">
      <PageHeader title="Agenda" />
      <ErrorState {...pageForbidden} />
    </div>
  );
}

function Agenda({
  managesOthers,
  inAgency,
  PropertySearch,
}: {
  managesOthers: boolean;
  inAgency: boolean;
  PropertySearch?: PropertySlots["Search"];
}) {
  const [{ ver, responsavel }, setAddress] = useQueryStates(address);
  const { data: members, isError: membersFailed } = useAllMembers();
  const { data: left = 0, isError: leftFailed } = useUnassignedCount(managesOthers);
  const personRef = useRef<HTMLSelectElement>(null);
  const [hasChosen, setHasChosen] = useState(false);
  const source = useFollowUpSource();

  const others = members?.filter(({ is_current_user }) => !is_current_user);
  const known =
    responsavel === everyone ||
    (responsavel === unassigned ? managesOthers : !others || others.some(({ id }) => id === responsavel));
  const person = known ? responsavel : mine;
  const assignee = assignees.has(person) ? assignees.get(person) : person;

  // Who works alone has nobody to choose. Once used, it stays: it has the focus.
  const asksWhose =
    inAgency || person !== mine || hasChosen || membersFailed || leftFailed || Boolean(others?.length) || left > 0;

  const showsBirthdays = ver === "aniversarios";
  const showsList = ver === "follow-ups";
  const showsCalendar = ver === null;
  const late = useLateFollowUps(assignee, showsList);
  const today = useTodayFollowUps(assignee, showsList);
  const next = useNextFollowUps(assignee, showsList);
  const birthdays = useBirthdays(showsBirthdays);
  const followUps = late.data && today.data && next.data && late.data.total + today.data.length + next.data.total;
  const result = showsBirthdays
    ? birthdays.data && resultText(birthdays.data.length, "aniversário", "aniversários")
    : followUps === undefined || showsCalendar
      ? undefined
      : resultText(followUps, "follow-up", "follow-ups");

  const ofPerson: { responsavel?: string } = person === mine ? {} : { responsavel: person };

  const choose = (value: string) => {
    setHasChosen(true);
    void setAddress({ responsavel: value });
  };

  return (
    <FollowUpProvider source={source} PropertySearch={PropertySearch}>
      <div data-full-width={showsCalendar || undefined} className={cn("space-y-6", !showsCalendar && "max-w-3xl")}>
        <PageHeader
          title="Agenda"
          actions={
            <div className="flex flex-wrap gap-2">
              <NewFollowUpButton />
              <NewVisitButton variant="outline" />
            </div>
          }
        />
        {/* Not above the lists: on a phone it would push the first thing to do out of the first screen. */}
        {showsCalendar && <SoundReminders onlyUntilChosen />}
        <nav aria-label="Agenda" className="flex border-b large-text:flex-wrap">
          <ViewLink href={{ pathname: "/agenda", query: ofPerson }} active={showsCalendar}>
            Calendário
          </ViewLink>
          <ViewLink href={{ pathname: "/agenda", query: { ver: "follow-ups", ...ofPerson } }} active={showsList}>
            Follow-ups
          </ViewLink>
          <ViewLink
            href={{ pathname: "/agenda", query: { ver: "aniversarios", ...ofPerson } }}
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
            {asksWhose && (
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
            )}
            {showsCalendar ? (
              <CalendarView assignee={assignee} />
            ) : (
              <FollowUpsView
                key={person}
                late={late}
                today={today}
                next={next}
                filtered={person !== mine && person !== everyone}
                unassigned={person === unassigned}
                inAgency={inAgency}
                onShowMine={() => {
                  choose(mine);
                  personRef.current?.focus();
                }}
              />
            )}
          </>
        )}
      </div>
    </FollowUpProvider>
  );
}
