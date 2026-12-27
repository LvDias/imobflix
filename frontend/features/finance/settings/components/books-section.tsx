"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { Wallet } from "lucide-react";
import { parseAsString, useQueryState } from "nuqs";
import { EmptyState } from "@/components/shared/empty-state";
import { FormSheet } from "@/components/shared/form-sheet";
import { useOwnAddress } from "@/components/shared/use-own-address";
import { Button } from "@/components/ui/button";
import { booksKey, useBooks, type Book } from "../../shared/api/use-books";
import { bookKinds } from "../../shared/components/book-picker";
import { whatIsBook } from "../../shared/components/book-states";
import { focusHeadingIfLost, RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { ManageBookForm } from "./manage-book-form";
import { NewBookForm } from "./new-book-form";
import { NewButton, Rows } from "../../shared/components/rows";
import { useFinanceAddress } from "../../shared/components/use-finance-address";

function accessText(memberIds: string[]) {
  if (memberIds.length === 0) return "Só você";
  return `Você e mais ${memberIds.length} ${memberIds.length === 1 ? "pessoa" : "pessoas"}`;
}

export function BooksSection({
  books,
  managesBooks,
  headingRef,
}: {
  books: Book[];
  managesBooks: boolean;
  headingRef: HeadingRef;
}) {
  const [asksNew, setCreating] = useQueryState("novo", parseAsString);
  const creating = useOwnAddress(asksNew);
  // What only enters a company book: who comes from there goes back to it.
  const cameFrom = creating === "comissoes" || creating === "taxas-de-aluguel" ? creating : undefined;
  const client = useQueryClient();
  const closeNew = () => void setCreating(null);
  const { livro, setAddress } = useFinanceAddress();
  // A list from before may lack a book that was created in another tab.
  const { isFetching, isError } = useBooks();
  const isGone = !isFetching && !isError && livro !== null && !books.some(({ id }) => id === livro);
  // Also on the way back to this page, when the book was removed after the person left it.
  useEffect(() => {
    // On the way back the page is not drawn again before this, and the reading has just started.
    if (isGone && client.isFetching({ queryKey: booksKey }) === 0) void setAddress({ livro: null }, { history: "replace" });
  }, [client, isGone, setAddress]);
  return (
    <div className="space-y-4">
      {managesBooks && (
        <FormSheet
          trigger={<NewButton>Criar livro</NewButton>}
          title="Criar livro"
          description={whatIsBook}
          open={creating === "1" || cameFrom !== undefined}
          onOpenChange={(open) => void setCreating(open ? "1" : null)}
          onCloseAutoFocus={() => focusHeadingIfLost(headingRef)}
        >
          <NewBookForm cameFrom={cameFrom} headingRef={headingRef} onClose={closeNew} />
        </FormSheet>
      )}
      {books.length === 0 && (
        <EmptyState
          icon={Wallet}
          title="Comece criando um livro"
          description={whatIsBook}
        />
      )}
      {books.length > 0 && (
        <Rows>
          {books.map((book) => (
            <li key={book.id} className="flex items-center justify-between gap-3 px-4 py-2 large-text:flex-wrap">
              <div className="min-w-0 py-1 text-sm">
                <p className="text-base font-semibold wrap-anywhere md:text-sm">{book.name}</p>
                <p className="text-muted-foreground">
                  {[bookKinds[book.kind], book.member_ids && accessText(book.member_ids)].filter(Boolean).join(" · ")}
                </p>
              </div>
              {managesBooks && (
                <RecordSheet
                  trigger={
                    <Button variant="outline" className="h-11 md:h-9" aria-label={`Gerenciar ${book.name}`}>
                      Gerenciar
                    </Button>
                  }
                  title={book.name}
                  noticeName="Livro"
                  description={bookKinds[book.kind]}
                  headingRef={headingRef}
                >
                  {(close) => <ManageBookForm book={book} headingRef={headingRef} onClose={close} />}
                </RecordSheet>
              )}
            </li>
          ))}
        </Rows>
      )}
    </div>
  );
}
