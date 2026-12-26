"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { Wallet } from "lucide-react";
import { parseAsString, useQueryState } from "nuqs";
import { EmptyState } from "@/components/shared/empty-state";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { booksKey, useBooks, type Book } from "../../shared/api/use-books";
import { bookKinds } from "../../shared/components/book-picker";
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
  const [creating, setCreating] = useQueryState("novo", parseAsString);
  const client = useQueryClient();
  const closeNew = () => void setCreating(null);
  const { livro, setAddress } = useFinanceAddress();
  // A list from before may lack a book that was created in another tab.
  const { isFetching, isError } = useBooks();
  const [removed, setRemoved] = useState<string>();
  const isRemovedHere = livro !== null && livro === removed;
  const isGone = !isFetching && !isError && livro !== null && !books.some(({ id }) => id === livro);
  // Also on the way back to this page, when the book was removed after the person left it.
  useEffect(() => {
    // On the way back the page is not drawn again before this, and the reading has just started.
    if (!isRemovedHere && !(isGone && client.isFetching({ queryKey: booksKey }) === 0)) return;
    void setAddress({ livro: null }, { history: "replace" });
  }, [client, isGone, isRemovedHere, setAddress]);
  return (
    <div className="space-y-4">
      {managesBooks && (
        <FormSheet
          trigger={<NewButton>Criar livro</NewButton>}
          title="Criar livro"
          open={creating === "1"}
          onOpenChange={(open) => void setCreating(open ? "1" : null)}
          onCloseAutoFocus={() => focusHeadingIfLost(headingRef)}
        >
          <NewBookForm headingRef={headingRef} onClose={closeNew} />
        </FormSheet>
      )}
      {books.length === 0 && (
        <EmptyState
          icon={Wallet}
          title="Comece criando um livro"
          description="Um livro reúne os lançamentos da empresa ou os pessoais. Você pode ter mais de um."
        />
      )}
      {books.length > 0 && (
        <Rows>
          {books.map((book) => (
            <li key={book.id} className="flex items-center justify-between gap-3 px-4 py-2">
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
                  description={bookKinds[book.kind]}
                  headingRef={headingRef}
                >
                  {(close) => (
                    <ManageBookForm
                      book={book}
                      headingRef={headingRef}
                      onRemoved={() => setRemoved(book.id)}
                      onClose={close}
                    />
                  )}
                </RecordSheet>
              )}
            </li>
          ))}
        </Rows>
      )}
    </div>
  );
}
