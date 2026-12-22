import { Badge } from "@/components/ui/badge";
import { profileLabels } from "@/features/customers/shared/components/contact-profiles";
import { LabelBadges } from "@/features/customers/shared/components/label-badge";
import type { ContactSummary } from "../api/use-contacts";

export function ProfileBadges({ profiles }: Pick<ContactSummary, "profiles">) {
  return profiles.map((profile) => (
    <Badge key={profile} variant="secondary">
      {profileLabels[profile]}
    </Badge>
  ));
}

export function ContactTags({ profiles, labels }: Pick<ContactSummary, "profiles" | "labels">) {
  if (profiles.length + labels.length === 0) return null;
  return (
    <div className="flex flex-wrap gap-1">
      <ProfileBadges profiles={profiles} />
      <LabelBadges labels={labels} />
    </div>
  );
}
