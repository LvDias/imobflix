import { SiteProblem } from "@/features/broker-site/components/site-problem";

export default function NoSite() {
  return (
    <main>
      <SiteProblem problem="missing" />
    </main>
  );
}
