"use client";

import { useEffect, useRef } from "react";
import Link from "next/link";
import {
  ArrowLeft,
  BookOpen,
  ChevronRight,
  CreditCard,
  PiggyBank,
  Scale,
  Tags,
  WalletCards,
  type LucideIcon,
} from "lucide-react";
import { cn } from "cn";
import { parseAsStringLiteral, useQueryState } from "nuqs";
import { SheetPage } from "@/components/shared/form-sheet";
import { useOwnAddress } from "@/components/shared/use-own-address";
import { Card } from "@/components/ui/card";
import { useCurrentUser } from "@/lib/session";
import { useBooks, type Book } from "../../shared/api/use-books";
import { BookPicker } from "../../shared/components/book-picker";
import { BookNotFound, NoBooks } from "../../shared/components/book-states";
import { FinanceBlock } from "../../shared/components/finance-block";
import { FinanceHeader } from "../../shared/components/finance-header";
import { BookContent, Showing, useOpenBook } from "../../shared/components/open-book";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { useLostText } from "../../shared/components/use-lost-text";
import { AccountBalancesSection } from "./account-balances-section";
import { AccountsSection } from "./accounts-section";
import { BooksSection } from "./books-section";
import { CardsSection } from "./cards-section";
import { CategoriesSection } from "./categories-section";
import { OpeningBalancesSection } from "./opening-balances-section";
import { RowsSkeleton } from "../../shared/components/rows";

const path = "/financeiro/ajustes";
// The sheets of the list of books are of no book.
const booksPage = "livros";
const sectionIds = ["livros", "contas", "saldo-das-contas", "cartoes", "categorias", "saldo-inicial"] as const;
type SectionId = (typeof sectionIds)[number];

const sections: Record<SectionId, { label: string; description: string; icon: LucideIcon }> = {
  livros: { label: "Livros e acesso", description: "Seus livros e quem pode ver cada um.", icon: BookOpen },
  contas: { label: "Contas bancárias", description: "De onde sai e onde entra o dinheiro.", icon: WalletCards },
  "saldo-das-contas": {
    label: "Saldo das contas",
    description: "Quanto há em cada conta, e se bate com o banco.",
    icon: Scale,
  },
  cartoes: { label: "Cartões", description: "Limite, fechamento e vencimento.", icon: CreditCard },
  categorias: { label: "Categorias", description: "Como você organiza receitas e gastos.", icon: Tags },
  "saldo-inicial": { label: "Saldo inicial", description: "Quanto havia no começo de cada ano.", icon: PiggyBank },
};

export function SettingsPage() {
  const query = useBooks();
  const { data: user } = useCurrentUser();
  const { href } = useFinanceAddress();
  const asked = useOwnAddress(useQueryState("secao", parseAsStringLiteral(sectionIds))[0]);
  const hasBalances = user?.account_balances_enabled ?? false;
  const section = asked === "saldo-das-contas" && !hasBalances ? null : asked;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const shown = useRef(section);
  const managesBooks = user?.workspace?.permissions.includes("finance:manage") ?? false;
  const withoutBooks = query.data?.length === 0;
  useLostText(booksPage, query.data !== undefined);

  useEffect(() => {
    if (shown.current === section) return;
    shown.current = section;
    (headingRef.current ?? document.querySelector("h1"))?.focus();
  }, [section]);

  if (withoutBooks && !(managesBooks && section === "livros")) {
    return (
      <div className="space-y-6">
        <FinanceHeader title="Financeiro" nav={false} />
        <NoBooks />
      </div>
    );
  }
  return (
    <div className="space-y-6">
      <FinanceHeader title="Ajustes do financeiro" nav={!withoutBooks} />
      <div className={cn(section && "lg:grid lg:grid-cols-[15rem_minmax(0,1fr)] lg:items-start lg:gap-8")}>
        <SectionList open={section} hasBalances={hasBalances} />
        {section && (
          <section aria-labelledby="ajustes-secao" className="space-y-4">
            <div>
              <Link
                href={href(path)}
                className="inline-flex min-h-11 items-center gap-1 rounded-md text-sm text-primary underline lg:hidden"
              >
                <ArrowLeft className="size-4" aria-hidden />
                Ajustes
              </Link>
              <h2 ref={headingRef} id="ajustes-secao" tabIndex={-1} className="text-base font-semibold">
                {sections[section].label}
              </h2>
            </div>
            <FinanceBlock
              query={query}
              errorText="Não foi possível carregar os ajustes."
              skeleton={<RowsSkeleton />}
            >
              {(books) =>
                section === "livros" ? (
                  <SheetPage value={booksPage}>
                    <BooksSection books={books} managesBooks={managesBooks} headingRef={headingRef} />
                  </SheetPage>
                ) : (
                  <SectionOfBook section={section} books={books} headingRef={headingRef} />
                )
              }
            </FinanceBlock>
          </section>
        )}
      </div>
    </div>
  );
}

function SectionList({ open, hasBalances }: { open: SectionId | null; hasBalances: boolean }) {
  const { href } = useFinanceAddress();
  return (
    <nav aria-label="Ajustes do financeiro" className={cn(open && "max-lg:hidden")}>
      <Card className="gap-0 py-0">
        <ul className="divide-y">
          {sectionIds.filter((id) => id !== "saldo-das-contas" || hasBalances).map((id) => {
            const { label, description, icon: Icon } = sections[id];
            return (
              <li key={id}>
                <Link
                  href={href(path, { secao: id })}
                  aria-current={id === open ? "page" : undefined}
                  className={cn(
                    "flex min-h-14 items-center gap-3 rounded-lg px-4 py-2 hover:bg-accent",
                    id === open && "bg-accent text-accent-foreground",
                  )}
                >
                  <Icon className="size-5 shrink-0 text-muted-foreground" aria-hidden />
                  <span className="flex-1">
                    <span className="block font-semibold">{label}</span>
                    {!open && <span className="block text-sm text-muted-foreground">{description}</span>}
                  </span>
                  {!open && <ChevronRight className="size-5 shrink-0 text-muted-foreground" aria-hidden />}
                </Link>
              </li>
            );
          })}
        </ul>
      </Card>
    </nav>
  );
}

const sectionContent = {
  contas: AccountsSection,
  "saldo-das-contas": AccountBalancesSection,
  cartoes: CardsSection,
  categorias: CategoriesSection,
  "saldo-inicial": OpeningBalancesSection,
};

function SectionOfBook({
  section,
  books,
  headingRef,
}: {
  section: keyof typeof sectionContent;
  books: Book[];
  headingRef: HeadingRef;
}) {
  const { openBook } = useFinanceAddress();
  const { book, onLost, leave } = useOpenBook(books);
  if (!book) return <BookNotFound onLeave={leave} />;
  const Content = sectionContent[section];
  return (
    <div className="space-y-4">
      <div className="md:max-w-80">
        <BookPicker books={books} book={book} onChange={openBook} />
      </div>
      <BookContent bookId={book.id} onLost={onLost}>
        <Content book={book} headingRef={headingRef} />
      </BookContent>
      <Showing text={`Mostrando o livro ${book.name}.`} bookId={book.id} />
    </div>
  );
}
