"use client";

import { usePathname } from "next/navigation";
import { Component } from "react";
import { useCurrentUser } from "@/lib/session";
import { ErrorState } from "./error-state";
import { pageForbidden } from "./messages";
import { canOpen, isActive, isTurnedOn, navItems } from "./nav-items";
import { PageHeader } from "./page-header";
import { PageNotFound } from "./page-not-found";
import { shownElement } from "./shown-element";
import { lossInSheets, lossOf, sayTextIsLost } from "./text-loss";
import { useTabTitle } from "./use-tab-title";
import { useUnsavedText } from "./use-unsaved-text";

export function PagePermission({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const { data: user } = useCurrentUser();
  const area = navItems.find(({ href }) => isActive(pathname, href));
  return (
    <Allowed page={children}>
      {area && !canOpen(area, user) && (isTurnedOn(area, user) ? <Forbidden title={area.label} /> : <TurnedOff />)}
    </Allowed>
  );
}

const unconfirmedForm = "form[data-unconfirmed]";

// `children`: what takes the place of the page when the person may not see it. The ones left behind go too, unless it is
// `alone`: the page of a single part, with the others still there and their text in them.
function Allowed({ page, alone = false, children }: { page: React.ReactNode; alone?: boolean; children: React.ReactNode }) {
  const hasUnsavedText = useUnsavedText();
  const findLoss = () => {
    const loss = lossInSheets(undefined, { onlyShown: alone });
    if (loss || !hasUnsavedText({ ignoresSending: true, onlyTyped: true, onlyShown: alone })) return loss ?? null;
    return lossOf(alone ? shownElement(unconfirmedForm) : document.querySelector(unconfirmedForm));
  };
  return <PageOrRefusal page={page} refusal={children} findLoss={findLoss} />;
}

// The page goes in the same commit that refuses it, and only a class can read the document before that.
class PageOrRefusal extends Component<{ page: React.ReactNode; refusal: React.ReactNode; findLoss: () => string | null }> {
  getSnapshotBeforeUpdate(before: { refusal: React.ReactNode }) {
    return !before.refusal && this.props.refusal ? this.props.findLoss() : null;
  }
  componentDidUpdate(_props: unknown, _state: unknown, loss: string | null) {
    if (loss) sayTextIsLost(loss);
  }
  render() {
    return this.props.refusal || this.props.page;
  }
}

function Forbidden({ title }: { title: string }) {
  return (
    <div className="space-y-6">
      <PageHeader title={title} />
      <ErrorState {...pageForbidden} />
    </div>
  );
}

// A part of Imóveis with a key of its own, which PagePermission does not know.
export function DevelopmentsOnly({ children }: { children: React.ReactNode }) {
  return <Allowed page={children} alone>{!useCurrentUser().data?.developments_enabled && <TurnedOff />}</Allowed>;
}

// A part of Imóveis with a key and a permission of its own, which PagePermission does not know.
export function RentalMonthsOnly({ children }: { children: React.ReactNode }) {
  const { data: user } = useCurrentUser();
  const canSee = user?.workspace?.permissions.includes("customer:document");
  return (
    <Allowed page={children} alone>
      {!user?.rental_months_enabled ? <TurnedOff /> : !canSee && <Forbidden title="Aluguéis do mês" />}
    </Allowed>
  );
}

function TurnedOff() {
  useTabTitle("Página não encontrada");
  return <PageNotFound />;
}
