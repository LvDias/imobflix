"use client";

import { usePathname } from "next/navigation";
import { Component } from "react";
import { useCurrentUser } from "@/lib/session";
import { ErrorState } from "./error-state";
import { pageForbidden } from "./messages";
import { canOpen, isActive, isTurnedOn, navItems } from "./nav-items";
import { PageHeader } from "./page-header";
import { PageNotFound } from "./page-not-found";
import { hasTypedInSheet, sayTextIsLost } from "./text-loss";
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

// `children`: what takes the place of the page, and of the ones left behind in it, when the person may not see it.
function Allowed({ page, children }: { page: React.ReactNode; children: React.ReactNode }) {
  const hasUnsavedText = useUnsavedText();
  return (
    <PageOrRefusal page={page} refusal={children} hasText={() => hasTypedInSheet() || hasUnsavedText({ ignoresSending: true, onlyTyped: true })} />
  );
}

// The page goes in the same commit that refuses it, and only a class can read the document before that.
class PageOrRefusal extends Component<{ page: React.ReactNode; refusal: React.ReactNode; hasText: () => boolean }> {
  getSnapshotBeforeUpdate(before: { refusal: React.ReactNode }) {
    return !before.refusal && Boolean(this.props.refusal) && this.props.hasText();
  }
  componentDidUpdate(_props: unknown, _state: unknown, losesText: boolean) {
    if (losesText) sayTextIsLost();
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
  return <Allowed page={children}>{!useCurrentUser().data?.developments_enabled && <TurnedOff />}</Allowed>;
}

// A part of Imóveis with a key and a permission of its own, which PagePermission does not know.
export function RentalMonthsOnly({ children }: { children: React.ReactNode }) {
  const { data: user } = useCurrentUser();
  const canSee = user?.workspace?.permissions.includes("customer:document");
  return (
    <Allowed page={children}>
      {!user?.rental_months_enabled ? <TurnedOff /> : !canSee && <Forbidden title="Aluguéis do mês" />}
    </Allowed>
  );
}

function TurnedOff() {
  useTabTitle("Página não encontrada");
  return <PageNotFound />;
}
