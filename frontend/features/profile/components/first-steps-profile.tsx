"use client";

import { FirstStep } from "@/components/shared/first-step";
import { useProfile } from "../api/use-profile";
import { profilePath } from "./steps";

export function FirstStepsProfile() {
  const { data: profile } = useProfile();
  if (!profile?.missing_publishing_items.length) return null;
  return <FirstStep href={profilePath}>Complete seu perfil quando puder</FirstStep>;
}
