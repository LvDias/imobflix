"use client";

import Link, { useLinkStatus } from "next/link";
import { usePathname } from "next/navigation";
import { Fragment, useRef, useState } from "react";
import { Ellipsis, Loader2 } from "lucide-react";
import { cn } from "cn";
import { brandName } from "@/lib/brand";
import { useCurrentUser } from "@/lib/session";
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { newAccountsFor } from "./account-kind";
import { AccountSwitcher } from "./account-switcher";
import { canOpen, isActive, navItems, phoneItems, type NavItem } from "./nav-items";

type Counters = Partial<Record<string, React.ReactNode>>;
type Help = Record<"sidebar" | "bar" | "more", React.ReactNode>;

export const sidebarItemClass =
  "relative flex h-9 w-full items-center gap-3 rounded-md px-3 text-sm transition-colors duration-150 ease-out hover:bg-sidebar-accent";
export const moreItemClass = "flex h-12 items-center gap-3 rounded-md px-3 text-base";

export function AppShell({
  counters = {},
  help,
  children,
}: {
  counters?: Counters;
  help?: Help;
  children: React.ReactNode;
}) {
  const pathname = usePathname();
  const { data: user, isPending } = useCurrentUser();
  const allowed = (item: NavItem) => canOpen(item, user);
  const hasPlace = (item: NavItem) => isPending || allowed(item);

  const { direct, more } = phoneItems(hasPlace);
  const accounts = user?.workspaces ?? [];
  const switcher = (side: "left" | "bottom") =>
    user?.workspace && (
      <AccountSwitcher accounts={accounts} activeId={user.workspace.id} creatable={newAccountsFor(user)} side={side} />
    );

  // One tree for both: the account may come with the page open, and what was typed in it has to stay.
  const hasMenu = !user || Boolean(user.workspace);
  return (
    <div className={hasMenu ? "min-h-dvh lg:pl-60" : undefined}>
      {hasMenu && (
        <a
          href="#conteudo"
          className="sr-only z-[60] rounded-md bg-background px-3 py-2 focus:not-sr-only focus:fixed focus:top-2 focus:left-2"
        >
          Pular para o conteúdo
        </a>
      )}
      {hasMenu && (
        <Sidebar
          account={switcher("left")}
          pathname={pathname} items={navItems.filter(hasPlace)} allowed={allowed} counters={counters} help={help?.sidebar} />
      )}
      {hasMenu ? (
        <header className="sticky top-0 z-40 flex h-14 items-center justify-between gap-3 border-b bg-background px-4 lg:hidden">
          <Link href="/" className="mr-auto shrink-0 text-base font-semibold">
            {brandName}
          </Link>
          {switcher("bottom")}
          {help?.bar}
        </header>
      ) : (
        <header className="flex h-14 items-center border-b bg-background px-4 text-base font-semibold">{brandName}</header>
      )}
      <main
        id="conteudo"
        tabIndex={-1}
        className={cn(
          "mx-auto w-full max-w-6xl px-4 py-6",
          hasMenu && "pb-24 in-data-account-changed:pb-68 has-data-full-width:max-w-none md:px-6 lg:px-8 lg:pb-6",
        )}
      >
        {children}
      </main>
      {hasMenu && (
        <BottomBar pathname={pathname} items={direct} more={more} allowed={allowed} counters={counters} help={help?.more} />
      )}
    </div>
  );
}

type NavProps = { pathname: string; items: NavItem[]; allowed: (item: NavItem) => boolean; counters: Counters; help?: React.ReactNode };

function Sidebar({ account, pathname, items, allowed, counters, help }: NavProps & { account: React.ReactNode }) {
  const main = items.slice(0, -1);
  const settings = items[items.length - 1];
  return (
    <aside className="fixed inset-y-0 left-0 hidden w-60 flex-col overflow-y-auto border-r border-sidebar-border bg-sidebar text-sidebar-foreground lg:flex">
      <Link href="/" className="m-3 flex h-9 items-center rounded-md px-3 text-base font-semibold">
        {brandName}
      </Link>
      {account && <div className="px-3 pb-3 [&>p]:px-3">{account}</div>}
      <nav aria-label="Principal" className="flex flex-1 flex-col px-3 pb-3">
        <ul className="flex flex-1 flex-col gap-1">
          {main.map((item) => (
            <li key={item.href} aria-hidden={!allowed(item)} className="min-h-9">
              {allowed(item) && (
                <SidebarLink item={item} active={isActive(pathname, item.href)} counter={counters[item.href]} />
              )}
            </li>
          ))}
          {help}
          <li className="mt-auto border-t border-sidebar-border pt-3 [[data-help]+&]:mt-0">
            <SidebarLink item={settings} active={isActive(pathname, settings.href)} />
          </li>
        </ul>
      </nav>
    </aside>
  );
}

// In the place of the icon, so that nothing moves.
function LinkIcon({ icon: Icon }: Pick<NavItem, "icon">) {
  const { pending } = useLinkStatus();
  return pending ? <Loader2 className="size-5 animate-spin" aria-hidden /> : <Icon className="size-5" aria-hidden />;
}

function LinkPending() {
  return useLinkStatus().pending && <span className="sr-only">, carregando</span>;
}

function SidebarLink({ item, active, counter }: { item: NavItem; active: boolean; counter?: React.ReactNode }) {
  return (
    <Link
      href={item.href}
      prefetch={item.isHeavy ? false : undefined}
      aria-current={active ? "page" : undefined}
      className={cn(
        sidebarItemClass,
        active &&
          "bg-sidebar-accent font-semibold text-sidebar-accent-foreground before:absolute before:inset-y-2 before:left-0 before:w-[3px] before:rounded-full before:bg-sidebar-primary",
      )}
    >
      <LinkIcon icon={item.icon} />
      <span>
        {item.label}
        {counter}
        <LinkPending />
      </span>
    </Link>
  );
}

// The names of five areas side by side: they grow with the screen, not with the text of the browser.
const bottomItemClass =
  "relative flex h-16 flex-1 flex-col items-center justify-center gap-1 text-[length:min(0.75rem,3.75vw)] leading-4 transition-colors duration-150 ease-out";
const bottomActiveClass =
  "font-semibold text-primary before:absolute before:inset-x-3 before:top-0 before:h-[3px] before:rounded-b-full before:bg-primary";

function BottomIcon({ icon, active }: { icon: NavItem["icon"]; active: boolean }) {
  return (
    <span className={cn("rounded-full px-4 py-1 transition-colors duration-150 ease-out", active && "bg-sidebar-accent")}>
      <LinkIcon icon={icon} />
    </span>
  );
}

function BottomBar({ pathname, items, more, allowed, counters, help }: NavProps & { more: NavItem[] }) {
  const [open, setOpen] = useState(false);
  const navigating = useRef(false);
  const moreActive = more.some((item) => isActive(pathname, item.href));
  return (
    <nav
      aria-label="Principal"
      className="fixed inset-x-0 bottom-0 z-40 border-t border-sidebar-border bg-sidebar pb-[env(safe-area-inset-bottom)] lg:hidden"
    >
      <ul className="flex">
        {items.map((item) => {
          if (!allowed(item)) return <li key={item.href} aria-hidden className="flex-1" />;
          const active = isActive(pathname, item.href);
          return (
            <li key={item.href} className="flex flex-1">
              <Link
                href={item.href}
                prefetch={item.isHeavy ? false : undefined}
                aria-current={active ? "page" : undefined}
                className={cn(bottomItemClass, active && bottomActiveClass)}
              >
                <BottomIcon icon={item.icon} active={active} />
                <span data-corner>
                  {item.label}
                  {counters[item.href]}
                  <LinkPending />
                </span>
              </Link>
            </li>
          );
        })}
        <li className="flex flex-1">
          <Sheet open={open} onOpenChange={setOpen}>
            <SheetTrigger className={cn(bottomItemClass, moreActive && bottomActiveClass)}>
              <BottomIcon icon={Ellipsis} active={moreActive} />
              <span data-corner>
                Mais
                {more.filter(allowed).map(({ href }) => (
                  <Fragment key={href}>{counters[href]}</Fragment>
                ))}
              </span>
            </SheetTrigger>
            <SheetContent
              side="bottom"
              className="max-h-dvh pb-[env(safe-area-inset-bottom)]"
              aria-describedby={undefined}
              onCloseAutoFocus={(event) => {
                // The page or the sheet that a row opened may already have the focus.
                if (navigating.current || document.activeElement !== document.body) event.preventDefault();
                navigating.current = false;
              }}
            >
              <SheetHeader className="pr-14">
                <SheetTitle>Mais opções</SheetTitle>
              </SheetHeader>
              {/* Loaded ahead, the heavy one too, but only with the sheet open: it closes on the tap, and the sign with it. */}
              <ul className="min-h-0 overflow-y-auto px-2 pb-4">
                {help}
                {more.filter(allowed).map((item) => {
                  const active = isActive(pathname, item.href);
                  const Icon = item.icon;
                  return (
                    <li key={item.href}>
                      <Link
                        href={item.href}
                        aria-current={active ? "page" : undefined}
                        onClick={() => {
                          navigating.current = !active;
                          setOpen(false);
                        }}
                        className={cn(
                          moreItemClass,
                          active && "bg-accent font-semibold text-accent-foreground",
                        )}
                      >
                        <Icon className="size-5" aria-hidden />
                        <span>
                          {item.label}
                          {counters[item.href]}
                        </span>
                      </Link>
                    </li>
                  );
                })}
              </ul>
            </SheetContent>
          </Sheet>
        </li>
      </ul>
    </nav>
  );
}
