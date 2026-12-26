"use client";

import { useQueryClient, type Query, type QueryClient } from "@tanstack/react-query";
import {
  createContext,
  Fragment,
  useContext,
  useEffect,
  useEffectEvent,
  useId,
  useInsertionEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { dropLeftBehind } from "./drop-left-behind";
import { SheetPage } from "./form-sheet";
import { sayTextIsLost, typedSheetsOf } from "./lost-text";
import { shownTitle } from "./shown-element";
import { refusalOf } from "./use-refused-record";

export type Area = "finance" | "properties" | "workspace-people";
const areas: Area[] = ["finance", "properties", "workspace-people"];
// What the customers read of the properties, or of only one.
const ofTheProperties =
  (id?: string) =>
  ({ queryKey: [area, kind, property] }: Query) =>
    area === "customers" && String(kind).startsWith("property-") && (!id || property === id);

// `scope`: only the pages that read it, a book for example. `everywhere`: also the page on the screen.
type Forgotten = { area: Area; scope?: string; everywhere?: boolean };
const pages = new Set<(forgotten: Forgotten) => void>();
const tellPages = (forgotten: Forgotten) => pages.forEach((page) => page(forgotten));

function forgetArea(queryClient: QueryClient, area: Area) {
  dropLeftBehind(queryClient, [area]);
  if (area === "properties") dropLeftBehind(queryClient, ["customers"], ofTheProperties());
}

const membersOfFinance = ["finance", "members"];
const removals = typeof window === "undefined" ? undefined : new BroadcastChannel("member-removal");

// Somebody left the account: no list that waits for its page keeps them.
export function forgetMember(queryClient: QueryClient) {
  for (const queryKey of [["workspace-people"], membersOfFinance]) {
    dropLeftBehind(queryClient, queryKey);
    void queryClient.invalidateQueries({ queryKey });
  }
  tellPages({ area: "workspace-people" });
  tellPages({ area: "finance", scope: "members" });
}

export function announceMemberRemoval() {
  removals?.postMessage(null);
}

// The readings that answer "not found" only when the book is gone. The others may miss only an invoice or a payment.
const ofTheBook = [
  "assets",
  "budgets",
  "card-debts",
  "card-usage",
  "cash-flow",
  "catalog",
  "charges",
  "entries",
  "loans",
  "net-worth",
  "opening-balances",
  "reserve",
  "summary",
];

// The page on the screen still listens to these: they answer like the one that was refused.
function refuse(queries: Query[], error: Error) {
  for (const query of queries) {
    if (query.state.data === undefined) continue;
    void query.cancel({ silent: true });
    query.setState({ data: undefined, dataUpdatedAt: 0, error, status: "error", fetchStatus: "idle" });
  }
}

function forgetProperty(queryClient: QueryClient, id: string, error: Error) {
  const cache = queryClient.getQueryCache();
  const parts = { queryKey: ["properties", "record", id] };
  dropLeftBehind(queryClient, parts.queryKey);
  dropLeftBehind(queryClient, ["customers"], ofTheProperties(id));
  refuse([...cache.findAll(parts), ...cache.findAll({ predicate: ofTheProperties(id) })], error);
}

function forgetBook(queryClient: QueryClient, id: string, error?: Error) {
  const queryKey = ["finance", id];
  dropLeftBehind(queryClient, queryKey);
  if (error) refuse(queryClient.getQueryCache().findAll({ queryKey }), error);
  tellPages({ area: "finance", scope: id });
}

// The readings that hold a form outlive the 5 minutes of the cache, so each reason to stop showing them drops them here,
// also when the page that read them is not the one on the screen.
function watchAreas(queryClient: QueryClient) {
  const cache = queryClient.getQueryCache();
  const refused = new WeakSet<Query>();
  type Workspace = components["schemas"]["CurrentUserWorkspaceDto"];
  const accountNow = () =>
    queryClient.getQueryData<components["schemas"]["CurrentUserDto"]>(currentUserKey)?.workspace ?? undefined;
  const booksNow = () => queryClient.getQueryData<{ id: string }[]>(["finance", "books"])?.map(({ id }) => id);
  let account: Workspace | undefined = accountNow();
  let books = booksNow() ?? [];

  function compareAccount() {
    const now = accountNow();
    if (!now) return;
    const before = account;
    account = now;
    if (before?.id !== now.id) return;
    const isLess = before.permissions.some((permission) => !now.permissions.includes(permission));
    if (before.role === now.role && !isLess) return;
    for (const area of areas) {
      forgetArea(queryClient, area);
      tellPages({ area });
    }
  }

  function compareBooks() {
    const now = booksNow();
    if (!now) return;
    const lost = books.filter((id) => !now.includes(id));
    books = now;
    for (const id of lost) {
      forgetBook(queryClient, id);
      // The page on the screen leaves the book right after this.
      setTimeout(() => dropLeftBehind(queryClient, ["finance", id]));
    }
  }

  function hearRefusal(query: Query, error: Error) {
    const area = areas.find((name) => name === query.queryKey[0]);
    const refusal = refusalOf(error);
    if (!area || !refusal) return;
    const [, scope, kind] = query.queryKey as string[];
    if (area === "properties" && scope === "record" && query.queryKey.length === 3) forgetProperty(queryClient, kind, error);
    if (refusal === "gone") {
      if (area === "finance" && ofTheBook.includes(kind)) forgetBook(queryClient, scope, error);
      return;
    }
    if (query.state.data !== undefined) query.setState({ data: undefined, dataUpdatedAt: 0 });
    // Once for each refusal: what is read again after it may be refused too.
    if (refused.has(query)) return;
    refused.add(query);
    forgetArea(queryClient, area);
    const others = { queryKey: [area], predicate: (other: Query) => other !== query && other.state.data !== undefined };
    void queryClient.resetQueries(others);
    tellPages({ area, everywhere: true });
  }

  return cache.subscribe((event) => {
    if (event.type !== "updated") return;
    const { query, action } = event;
    if (action.type === "error") return hearRefusal(query, action.error);
    if (action.type !== "success") return;
    refused.delete(query);
    if (query.queryKey[0] === currentUserKey[0]) compareAccount();
    if (query.queryKey[0] === "finance" && query.queryKey[1] === "books") compareBooks();
  });
}

export function AreaWatch() {
  const queryClient = useQueryClient();
  useEffect(() => watchAreas(queryClient), [queryClient]);
  useEffect(() => {
    const forget = () => forgetMember(queryClient);
    removals?.addEventListener("message", forget);
    return () => removals?.removeEventListener("message", forget);
  }, [queryClient]);
  return null;
}

const Scopes = createContext<React.RefObject<Set<string>> | undefined>(undefined);

// Says that the page shows this book, or another reading that may be forgotten alone.
export function useScope(scope: string | undefined) {
  const scopes = useContext(Scopes);
  useLayoutEffect(() => {
    if (scope) scopes?.current.add(scope);
  }, [scope, scopes]);
}

// A page that Next keeps hidden goes on holding what it drew, also after its readings were dropped. It starts over, and
// says on the way back what was lost, or as it goes away.
// The page of a `record` drops by itself what it showed, and says so (useErasedRecord): here only as it goes away.
export function AreaPage({ area, record, children }: { area: Area; record?: string; children: React.ReactNode }) {
  const ownId = useId();
  const page = record ?? ownId;
  const [times, setTimes] = useState(0);
  const isShown = useRef(false);
  const losesText = useRef(false);
  const scopes = useRef(new Set<string>());

  const forget = useEffectEvent(({ area: forgotten, scope, everywhere }: Forgotten) => {
    if (forgotten !== area || (scope && !scopes.current.has(scope))) return;
    const typed = typedSheetsOf(page);
    if (record) {
      if (!isShown.current) losesText.current ||= typed.length > 0;
      return;
    }
    if (isShown.current && !everywhere) {
      // It reads again by itself, and may close what was open.
      if (typed.length > 0) setTimeout(() => typed.some((footer) => !footer.isConnected) && sayTextIsLost(), 100);
      return;
    }
    if (isShown.current) {
      if (typed.length > 0) sayTextIsLost();
    } else losesText.current ||= typed.length > 0;
    scopes.current.clear();
    setTimes((before) => before + 1);
  });

  // The other effects of a page stop while it is hidden.
  useInsertionEffect(() => {
    const hear = (forgotten: Forgotten) => forget(forgotten);
    pages.add(hear);
    return () => {
      pages.delete(hear);
      if (losesText.current) sayTextIsLost();
    };
  }, []);
  useLayoutEffect(() => {
    isShown.current = true;
    return () => {
      isShown.current = false;
    };
  }, []);
  useEffect(() => {
    if (losesText.current && !record) sayTextIsLost();
    losesText.current = false;
  }, [record]);
  useEffect(() => {
    if (times === 0) return;
    // After the sheets that closed say where they leave the focus.
    const timer = setTimeout(() => {
      if (isShown.current && document.activeElement === document.body) shownTitle()?.focus();
    });
    return () => clearTimeout(timer);
  }, [times]);

  return (
    <SheetPage value={page}>
      <Scopes value={scopes}>
        <Fragment key={times}>{children}</Fragment>
      </Scopes>
    </SheetPage>
  );
}
