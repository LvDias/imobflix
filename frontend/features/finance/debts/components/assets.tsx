"use client";

import { useRef } from "react";
import { Landmark } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { Money } from "@/components/shared/money-text";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import type { Book } from "../../shared/api/use-books";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordSheet } from "../../shared/components/record-sheet";
import { NewButton, RowButton } from "../../shared/components/rows";
import { shownDate } from "../../shared/periods";
import { useAssets, type Asset } from "../api/net-worth";
import { assetKinds } from "../texts";
import { AssetForm } from "./asset-form";
import { DebtRowsSkeleton } from "./card-debts";
import { SectionHeader } from "./section-header";

export function Assets({ book }: { book: Book }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const wide = useMediaQuery("(min-width: 768px)");
  const sheet = (trigger: React.ReactElement, asset?: Asset) => (
    <RecordSheet
      trigger={trigger}
      title={asset?.name ?? "Novo bem"}
      noticeName={asset ? "Bem" : "Novo bem"}
      description={`Livro: ${bookLabel(book)}`}
      headingRef={headingRef}
    >
      {(close) => <AssetForm bookId={book.id} asset={asset} headingRef={headingRef} onClose={close} />}
    </RecordSheet>
  );
  const nameOf = (asset: Asset) => sheet(<RowButton>{asset.name}</RowButton>, asset);
  return (
    <section aria-labelledby="bens" className="min-w-0 space-y-4">
      <SectionHeader id="bens" title="Bens" headingRef={headingRef} action={sheet(<NewButton>Novo bem</NewButton>)}>
        <p>Bens da empresa ou seus, não os imóveis que você anuncia.</p>
      </SectionHeader>
      <FinanceBlock
        query={useAssets(book.id)}
        errorText="Não foi possível carregar os bens."
        skeleton={<DebtRowsSkeleton />}
      >
        {({ data }) => {
          if (data.length === 0) {
            return (
              <EmptyState
                icon={Landmark}
                title="Nenhum bem cadastrado"
                description="Inclua imóveis, veículos e equipamentos para calcular o patrimônio."
                action={sheet(<NewButton>Novo bem</NewButton>)}
              />
            );
          }
          return wide ? (
            <div className="rounded-xl border bg-card">
              <Table className="table-fixed">
                <TableCaption className="sr-only">Bens, do maior valor para o menor</TableCaption>
                <TableHeader>
                  <TableRow>
                    <TableHead className="pl-4">Bem</TableHead>
                    <TableHead className="w-[7rem]">Tipo</TableHead>
                    <TableHead className="w-[7rem]">Avaliado em</TableHead>
                    <TableHead className="w-[10.5rem] pr-4 text-right">Valor</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {data.map((asset) => (
                    <TableRow key={asset.id}>
                      <TableCell className="pl-4 whitespace-normal">{nameOf(asset)}</TableCell>
                      <TableCell>{assetKinds[asset.kind]}</TableCell>
                      <TableCell className="tabular-nums">{shownDate(asset.valued_on)}</TableCell>
                      <TableCell className="pr-4 text-right">
                        <Money cents={asset.value} />
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
          ) : (
            <ul className="divide-y rounded-xl border bg-card">
              {data.map((asset) => (
                <li key={asset.id} className="space-y-1 px-4 py-3 text-sm">
                  {nameOf(asset)}
                  <p className="font-semibold">
                    <Money cents={asset.value} />
                  </p>
                  <p className="text-muted-foreground tabular-nums">
                    {assetKinds[asset.kind]} · Avaliado em {shownDate(asset.valued_on)}
                  </p>
                </li>
              ))}
            </ul>
          );
        }}
      </FinanceBlock>
    </section>
  );
}
