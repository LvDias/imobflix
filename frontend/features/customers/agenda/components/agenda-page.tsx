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

// In one line with the tabs: the calendar needs the height.
const besideTheTabs =
  "md:w-72 md:pb-1 md:[&_[data-slot=field-label]]:w-auto md:[&_[data-slot=field-label]]:shrink-0 md:[&_[data-slot=field]]:flex-row md:[&_[data-slot=field]]:items-center";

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
      <div
        data-full-width={showsCalendar || undefined}
        className={
          showsCalendar
            ? // The calendar takes what is left of the screen: all of it, less the space around `main` and the bars of the app.
              "space-y-4 md:flex md:min-h-[calc(100dvh-11rem)] md:flex-col lg:min-h-[calc(100dvh-3rem)]"
            : "max-w-3xl space-y-6"
        }
      >
        <PageHeader
          title="Agenda"
          actions={
            <div className="flex flex-wrap gap-2">
              <NewFollowUpButton />
              <NewVisitButton variant="outline" />
            </div>
          }
        />
        <div className={showsCalendar ? "space-y-4 md:flex md:items-end md:justify-between md:gap-4 md:space-y-0 md:border-b" : "space-y-6"}>
          <nav aria-label="Agenda" className={cn("flex border-b large-text:flex-wrap", showsCalendar && "md:shrink-0 md:border-b-0")}>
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
          {asksWhose && !showsBirthdays && (
            <div className={showsCalendar ? besideTheTabs : "md:max-w-xs"}>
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
        </div>
        <ResultMessage scope={`${ver} ${person}`} text={result} />
        {showsBirthdays ? (
          <BirthdaysView query={birthdays} />
        ) : showsCalendar ? (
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
      </div>
    </FollowUpProvider>
  );
}
