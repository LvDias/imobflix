"use client";

import { ImproveText } from "@/features/assistant/components/improve-text";
import { ProfilePage } from "@/features/profile/components/profile-page";

export function ProfileWithAi() {
  return <ProfilePage improveText={ImproveText} />;
}
