import { AppShell } from "@/components/shared/app-shell";
import { PagePermission } from "@/components/shared/page-permission";
import { PageProviders } from "@/components/shared/page-providers";
import { TermsPageNotice, TermsWatch } from "@/components/shared/terms-watch";
import { AssistantEntry, AssistantProvider } from "@/features/assistant/components/assistant-entry";
import { CatalogueWatch } from "@/features/catalogue/shared/components/catalogue-watch";
import { PushWatch } from "@/features/customers/agenda/components/push-reminders";
import { RemindersWatch } from "@/features/customers/agenda/components/reminders-watch";
import { ErasureWatch } from "@/features/customers/privacy/components/erasure-watch";
import { LateRentsCount } from "@/features/customers/properties/components/late-rents-count";
import { CustomersWatch } from "@/features/customers/shared/components/customers-watch";
import { DashboardsWatch } from "@/features/dashboards/components/dashboards-watch";
import { FinanceMenuCount } from "@/features/finance/shared/components/finance-menu-count";
import { FinanceWatch } from "@/features/finance/shared/components/finance-watch";
import { MySiteWatch } from "@/features/my-site/components/my-site-watch";
import { PropertiesWatch } from "@/features/properties/shared/components/properties-watch";
import { SessionGuard } from "@/features/session/components/session-guard";
import { PeopleWatch } from "@/features/workspace/components/people-watch";

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <PageProviders>
      <TermsWatch>
        <AssistantProvider>
          <AppShell
            counters={{ "/financeiro": <FinanceMenuCount />, "/imoveis": <LateRentsCount /> }}
            help={{
              sidebar: <AssistantEntry place="sidebar" />,
              bar: <AssistantEntry place="bar" />,
              more: <AssistantEntry place="more" />,
            }}
          >
            <TermsPageNotice />
            <SessionGuard>
              <CustomersWatch />
              <RemindersWatch />
              <PushWatch />
              <PropertiesWatch />
              <MySiteWatch />
              <CatalogueWatch />
              <FinanceWatch />
              <DashboardsWatch />
              <PeopleWatch />
              <PagePermission>
                <ErasureWatch>{children}</ErasureWatch>
              </PagePermission>
            </SessionGuard>
          </AppShell>
        </AssistantProvider>
      </TermsWatch>
    </PageProviders>
  );
}
