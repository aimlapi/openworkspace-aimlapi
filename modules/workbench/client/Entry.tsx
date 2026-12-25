import { callCapability } from "@open-workspace/client-core/capabilities";
import { useT } from "@open-workspace/client-core/i18n";
import { Button } from "@open-workspace/client-core/ui/Button";
import { ChartColumn, LayoutGrid, Users } from "@open-workspace/client-core/ui/icons";
import type { GroupDetail } from "@open-workspace/core/groups";
import { useEffect, useState } from "react";
import { groupsWaiting, pendingAccess } from "./responsibilities";

const entries = {
  desk: { icon: LayoutGrid, label: "workbench.desk.title", href: "#/workbench?view=desk" },
  statistics: { icon: ChartColumn, label: "workbench.statistics", href: "#/workbench?view=statistics" },
  management: { icon: Users, label: "workbench.manage.title", href: "#/workbench?view=management" },
} as const;

/** A quiet way from one page of the Workbench to another. A narrow header shows its symbol alone; the name stays readable to assistive technology. */
export function Entry({ to, from, waiting }: { to: keyof typeof entries; from?: "desk"; waiting?: boolean }) {
  const t = useT();
  const { icon, label, href } = entries[to];
  return <Button href={href + (from ? "&from=" + from : "")} icon={icon} className="wb-entry" title={t(label)}>
    <span>{t(label)}</span>
    {waiting && <span className="wb-duty-indicator" role="img" aria-label={t("workbench.manage.pending")}/>}
  </Button>;
}

/** Whether someone waits for this person's decision, for the mark on the management entry. A source that does not answer adds none. */
export function useWaitingForMe(requests: boolean, groups: boolean) {
  const [waiting, setWaiting] = useState(false);
  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    const found = (answer: boolean) => { if (answer && !signal.aborted) setWaiting(true); };
    setWaiting(false);
    if (requests) void pendingAccess(signal).then(({ pending }) => found(pending.length > 0), () => {});
    if (groups) void callCapability<GroupDetail[]>("organization.group.browse", { filter: "my_groups" }, { signal })
      .then(mine => found(groupsWaiting(mine)), () => {});
    return () => controller.abort();
  }, [requests, groups]);
  return waiting;
}
