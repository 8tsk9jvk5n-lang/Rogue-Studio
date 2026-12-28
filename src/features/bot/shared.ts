import type { BotOverview, Role } from "../../lib/types";

export const ROLES: { value: Role; label: string }[] = [
  { value: "everyone", label: "Everyone" },
  { value: "subscriber", label: "Subscribers" },
  { value: "vip", label: "VIPs" },
  { value: "moderator", label: "Moderators" },
  { value: "broadcaster", label: "Broadcaster only" },
];

export const roleLabel = (r: Role) => ROLES.find((x) => x.value === r)?.label ?? r;

export interface TabProps {
  data: BotOverview;
  setData(d: BotOverview): void;
}
