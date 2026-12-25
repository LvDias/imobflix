"use client";

import Link from "next/link";
import { newAccounts } from "@/components/shared/account-kind";
import { useSwitchAccount, type Account } from "@/components/shared/account-list";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { Button } from "@/components/ui/button";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCurrentUser } from "@/lib/session";
import type { MyDepartedProperty, MyDeparture } from "../api/use-record";
import { Section } from "./held-deals";

const buttonClass = "h-11 w-full whitespace-normal aria-disabled:opacity-50 md:h-9 md:w-fit";

export function useOwnAccount() {
  const { data: user } = useCurrentUser();
  // The person may also help in the individual account of somebody else.
  const own = user?.workspaces?.find(({ kind, role }) => kind === "individual" && role === "owner");
  return { own, isOpen: Boolean(own && user?.workspace?.id === own.id) };
}

type Counted = { arrived: number; total: number };
type Words = { one: string; many: string; path: string };
const customers: Words = { one: "cliente", many: "clientes", path: "/clientes?chegada=pendentes" };
const properties: Words = { one: "imóvel", many: "imóveis", path: "/imoveis?chegada=pendentes" };

const count = (n: number, { one, many }: Words) => `${n} ${n === 1 ? one : many}`;
export const customersOf = ({ customers_arrived: arrived, customers_waiting }: MyDeparture): Counted => ({
  arrived,
  total: arrived + customers_waiting,
});
export const propertiesOf = ({ properties_arrived: arrived, properties_total: total }: MyDeparture): Counted => ({ arrived, total });

export function isWaiting(departure: MyDeparture) {
  const { arrived, total } = propertiesOf(departure);
  return departure.customers_waiting > 0 || total > arrived;
}

export function progressText({ arrived, total }: Counted, words: Words = customers) {
  return `${arrived === 1 ? "Chegou" : "Chegaram"} ${arrived} de ${count(total, words)}.`;
}

export function waitingText(...departures: MyDeparture[]) {
  const [people, places] = [customersOf, propertiesOf].map((countOf) =>
    departures.map(countOf).reduce((sum, { arrived, total }) => sum + total - arrived, 0),
  );
  const parts = [people > 0 && count(people, customers), places > 0 && count(places, properties)].filter(Boolean);
  return `${parts.join(" e ")} ${people + places === 1 ? "espera" : "esperam"} por você.`;
}

// Paused, the account alone does not bring them.
export const createText = ({ is_delivery_paused }: MyDeparture) =>
  `Crie a sua conta individual, que é grátis${is_delivery_paused ? "" : ", para receber"}.`;

export function CreateAccount() {
  return (
    <Button asChild className={buttonClass}>
      <Link href={newAccounts.individual.path}>Criar conta individual</Link>
    </Button>
  );
}

// Where they are is the individual account, which may not be the one on the screen.
function GoToAccount({ own, isOpen, path, children }: { own: Account; isOpen: boolean; path?: string; children: string }) {
  const switching = useSwitchAccount();
  if (isOpen) {
    return path ? (
      <Button asChild variant="outline" className={buttonClass}>
        <Link href={path}>{children}</Link>
      </Button>
    ) : null;
  }
  const isPending = switching.pendingId !== undefined;
  return (
    <>
      {switching.failure && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{switching.failure.text}</FormAlert>
        </div>
      )}
      <Button variant="outline" className={buttonClass} aria-disabled={isPending} onClick={() => void switching.open(own, path)}>
        {isPending ? "Trocando…" : children}
      </Button>
    </>
  );
}

function Progress({ counted, words, opensAccount }: { counted: Counted; words: Words; opensAccount: boolean }) {
  const { own, isOpen } = useOwnAccount();
  const { arrived, total } = counted;
  const isDone = arrived === total;
  return (
    <>
      {own && !isDone && (
        <p className="text-sm">{progressText(counted, words)} Você pode sair desta página.</p>
      )}
      {/* Speaks only at the end, and not at each reading. */}
      <div role="status" className="text-sm empty:sr-only">
        {isDone && (total === 1 ? `Seu ${words.one} chegou.` : `Seus ${total} ${words.many} chegaram.`)}
      </div>
      {own && isDone && (
        <GoToAccount own={own} isOpen={isOpen} path={words.path}>
          {total === 1 ? `Ver o ${words.one} que chegou` : `Ver os ${words.many} que chegaram`}
        </GoToAccount>
      )}
      {own && !isDone && arrived > 0 && opensAccount && (
        <GoToAccount own={own} isOpen={isOpen}>
          Abrir a conta individual
        </GoToAccount>
      )}
    </>
  );
}

// Not while the delivery is paused: nothing is being tried again.
const isTrying = ({ is_late, is_delivery_paused }: MyDeparture) => is_late && !is_delivery_paused;

function Late({ withProperties }: { withProperties: boolean }) {
  return (
    <p className="text-sm">
      Alguns clientes {withProperties && "ou imóveis "}estão demorando para chegar. Estamos tentando de novo e você não
      precisa fazer nada.
    </p>
  );
}

// Only of customers: no sentence with a date may speak of a property.
export function DocumentsTerm({ departure }: { departure: MyDeparture }) {
  const { documents_until, documents_until_customers: some, customers_waiting } = departure;
  if (!documents_until) return null;
  const day = formatDay(documents_until);
  return (
    <p className="text-sm">
      <strong className="font-semibold">
        {some < customers_waiting ? `Para ${some} deles, crie até o fim do dia ${day}.` : `Crie até o fim do dia ${day}.`}
      </strong>{" "}
      Depois, CPF ou CNPJ, RG, endereço, nascimento, estado civil, profissão e arquivos podem ser apagados, e não dá para
      recuperar.
    </p>
  );
}

export function MyCustomers({ departure }: { departure: MyDeparture }) {
  const { own } = useOwnAccount();
  const counted = customersOf(departure);
  const waiting = departure.customers_waiting;
  if (counted.total === 0) return null;
  return (
    <Section title="Seus clientes">
      {!own && waiting > 0 && (
        <>
          <p className="text-sm">
            <strong className="font-semibold">
              {count(waiting, customers)} {waiting === 1 ? "espera" : "esperam"} por você.
            </strong>{" "}
            {createText(departure)}
          </p>
          <DocumentsTerm departure={departure} />
          <p className="text-sm">
            {waiting === 1
              ? "Enquanto espera, ninguém abre os dados dele, nem você."
              : "Enquanto esperam, ninguém abre os dados deles, nem você."}
          </p>
          <CreateAccount />
        </>
      )}
      <Progress counted={counted} words={customers} opensAccount />
      {isTrying(departure) && <Late withProperties={departure.properties_total > 0} />}
    </Section>
  );
}

export function MyProperties({ departure, rows }: { departure: MyDeparture; rows: MyDepartedProperty[] }) {
  const { own, isOpen } = useOwnAccount();
  const counted = propertiesOf(departure);
  const people = customersOf(departure);
  const waiting = counted.total - counted.arrived;
  if (rows.length === 0) return null;
  return (
    <Section title="Seus imóveis">
      {!own && waiting > 0 && (
        <>
          <p className="text-sm">
            <strong className="font-semibold">
              {count(waiting, properties)} {waiting === 1 ? "espera" : "esperam"} por você.
            </strong>{" "}
            {!departure.is_delivery_paused &&
              `${waiting === 1 ? "Ele chega" : "Eles chegam"} na sua conta individual, com fotos e arquivos. `}
            {waiting === 1
              ? "Enquanto espera, ninguém abre os dados dele, nem você."
              : "Enquanto esperam, ninguém abre os dados deles, nem você."}
          </p>
          {/* Seus clientes already has it. */}
          {departure.customers_waiting === 0 && <CreateAccount />}
        </>
      )}
      {counted.total > 0 && (
        <Progress
          counted={counted}
          words={properties}
          opensAccount={people.arrived === 0 || people.arrived === people.total}
        />
      )}
      <p className="text-sm">Aqui aparece só o código de cada um.</p>
      <ul className="list-disc space-y-1 pl-5 text-sm">
        {rows.map(({ code, has_left, arrived_as }) => (
          <li key={code}>
            {code}:{" "}
            {/* "Ainda não chegou" is also for one that never will: another word would tell what the agency answered. */}
            {arrived_as ? "chegou" : has_left ? "ainda não chegou" : "espera um negócio retido terminar"}
            {arrived_as && isOpen && (
              <>
                {" "}
                como{" "}
                <Link
                  href={`/imoveis/${arrived_as.property_id}`}
                  className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
                >
                  {arrived_as.code}
                </Link>
              </>
            )}
          </li>
        ))}
      </ul>
      {waiting > 0 && (
        <p className="text-sm">
          {!departure.is_delivery_paused &&
            "Um imóvel chega depois dos clientes ligados a ele. As fotos chegam depois do imóvel, uma a uma. "}
          Um imóvel com locação em vigor ainda não chega à sua conta. Por enquanto, não há nada que você possa fazer aqui.
        </p>
      )}
      {isTrying(departure) && people.total === 0 && <Late withProperties />}
    </Section>
  );
}
