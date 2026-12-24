import assert from "node:assert/strict";
import { test } from "node:test";
import type { ApprovalHubItem, ApprovalRequestDetail, ApprovalTemplateView } from "@open-workspace/core/approvals";
import type { WorkspaceRequest } from "@open-workspace/core/request";
import { accountsServerOn, type Headers } from "./testing.ts";

/*
 * A workspace that has been used for a while: more approval requests than one read of the store brings. What waits
 * for a person must still be in their list, however many newer requests of other people there are (BP55 B.2, B.4).
 */

const DAY = 86_400_000;
const OTHERS = 520;
interface Listed { items: ApprovalHubItem[]; hasMore?: boolean }

for (const engine of ["sqlite", "postgres"] as const) test(`${engine}: a busy workspace hides no approval from the people it belongs to`, { timeout: 300_000 }, async t => {
  // Testing also checks every answer against the output its capability declares.
  const api = await accountsServerOn(t, engine, { WORKSPACE_TESTING: "1", WORKSPACE_WORKER: "embedded" });
  const { approvals } = api.database;
  const ada = await api.person("ada", "owner", "default", 900_000);
  const grace = await api.person("grace", "member", "default", 900_000);
  const linus = await api.person("linus", "member", "default", 900_000);
  const eve = await api.person("eve", "member", "default", 900_000);
  const bob = await api.person("bob", "member", "default", 900_000);
  const zoe = await api.person("zoe", "member", "default", 900_000);
  const ok = async <T>(id: string, input: object, who: Headers): Promise<T> => {
    const { status, body } = await api.capability(id, input, who);
    assert.equal(status, 200, `${id}: ${JSON.stringify(body)}`);
    return body as T;
  };
  const listed = (input: object, who: Headers) => ok<Listed>("approvals.hub.list", input, who);
  const ids = (list: Listed) => list.items.map(item => item.id);

  const template = await ok<ApprovalTemplateView>("approvals.template.create", {
    name: "Purchase", category: "finance", publish: true,
    formSchema: { fields: [{ id: "what", label: "What", type: "short_text" }] },
    chainSpec: { nodes: [{ id: "review", kind: "step", label: "Review", mode: "any_one", target: { kind: "users", userIds: ["grace"] } }] },
  }, ada);
  const submit = (title: string) => ok<ApprovalRequestDetail>("approvals.request.create", {
    templateId: template.id, title, formValues: { what: title }, copyToUserIds: ["eve"],
  }, linus);
  const file = await ok<{ id: string }>("office.document.create", { name: "Budget", kind: "sheet" }, grace);
  const access = await ok<WorkspaceRequest>("drive.access.request", { id: file.id, role: "viewer" }, linus);
  const decided = await submit("Decided");
  await ok("approvals.request.decide", { id: decided.id, decision: "approved" }, grace);
  const waiting = await submit("Waiting");

  // Everything stored below is newer than these two.
  const now = Date.now() + 1;
  const model = await approvals.getRequest("default", waiting.id);
  const [step] = await approvals.listSteps("default", waiting.id);
  assert.ok(model && step);
  await approvals.atomically(async store => {
    for (let i = 0; i < OTHERS; i++) {
      const id = `other-${String(i).padStart(4, "0")}`;
      const at = now + i;
      await store.putRequest({ ...model, id, title: "Someone else's", requesterId: "ada", copyToUserIds: [], createdAt: at, updatedAt: at });
      await store.putStep({
        ...step, id: `${id}-step`, requestId: id, assignedUserIds: ["bob"], assignedMeta: [{ userId: "bob" }], ap3RequestId: null, decisions: [],
      });
    }
    // Finished more than a year ago, which is what a sweep of the retention rules looks for.
    for (let i = 0; i < 3; i++) {
      const at = now - 400 * DAY + i;
      await store.putRequest({ ...model, id: `past-${i}`, requesterId: "ada", copyToUserIds: [], status: "approved", createdAt: at, updatedAt: at, completedAt: at });
    }
  });

  await t.test("each view finds its own, over HTTP and MCP", async () => {
    assert.deepEqual(ids(await listed({ view: "awaiting_me", state: "pending", kind: "template" }, grace)), [waiting.id]);
    assert.deepEqual(ids(await listed({ view: "decided_by_me", kind: "template" }, grace)), [decided.id]);
    assert.deepEqual(ids(await listed({ view: "copied_to_me" }, eve)).sort(), [decided.id, waiting.id].sort());
    assert.deepEqual(ids(await listed({ view: "sent", kind: "template" }, linus)).sort(), [decided.id, waiting.id].sort());
    for (const who of [grace, eve, linus]) {
      assert.deepEqual(ids(await listed({ view: "all", kind: "template" }, who)).sort(), [decided.id, waiting.id].sort());
    }
    assert.deepEqual(ids(await listed({ view: "all", kind: "template", personId: "linus" }, grace)).sort(), [decided.id, waiting.id].sort());
    assert.deepEqual(ids(await ok<Listed>("approvals.request.list", { view: "decided_by_me", completedFrom: now - DAY }, grace)), [decided.id]);
    const { status, body } = await api.mcp("tools/call", { name: "approvals_hub_list", arguments: { view: "awaiting_me", kind: "template" } }, grace);
    assert.equal(status, 200);
    assert.deepEqual(ids(JSON.parse(body.result.content[0].text)), [waiting.id]);
  });

  await t.test("a list goes on to its end, and tells no one of what they may not see", async () => {
    const found: string[] = [];
    for (let offset = 0; ; offset += 100) {
      const page = await listed({ view: "awaiting_me", state: "pending", limit: 100, offset }, bob);
      found.push(...ids(page));
      assert.equal(Boolean(page.hasMore), found.length < OTHERS, `after ${found.length}`);
      if (!page.hasMore) break;
    }
    assert.equal(found.length, OTHERS);
    assert.deepEqual(found, [...new Set(found)].sort().reverse());
    assert.deepEqual(await listed({ view: "all" }, zoe), { items: [] });
    // One of Grace's two requests fits, and the one that follows is hers too.
    const first = await listed({ view: "all", kind: "template", limit: 1 }, grace);
    assert.equal(first.hasMore, true);
    const second = await listed({ view: "all", kind: "template", limit: 1, offset: 1 }, grace);
    assert.equal(second.hasMore, undefined);
    assert.deepEqual([...ids(first), ...ids(second)].sort(), [decided.id, waiting.id].sort());
  });

  await t.test("someone who asks for access is not hidden by the approvals that came after", async () => {
    await submit("Newer one");
    await submit("Newer two");
    const { items } = await listed({ view: "awaiting_me", kind: "access", limit: 1 }, grace);
    assert.deepEqual(items.map(item => item.subjectRefId), [access.id]);
  });

  await t.test("a sweep of the retention rules looks at the oldest", async () => {
    const swept = await ok<{ inspected: number; purged: number }>("approvals.retention.sweep", { olderThanDays: 365, dryRun: true }, ada);
    assert.deepEqual([swept.inspected, swept.purged], [3, 3]);
  });

  await t.test("the report has every request, and the template can be saved after it", async () => {
    const report = await ok<{ id: string }>("office.document.create", { name: "Purchases", kind: "base" }, ada);
    const { template: { updatedAt } } = await ok<{ template: ApprovalTemplateView }>("approvals.template.get", { id: template.id }, ada);
    assert.equal(updatedAt, template.updatedAt);
    const synced = await ok<{ tableId: string; syncedCount: number }>("approvals.reporting.sync", { templateId: template.id, baseFileId: report.id }, ada);
    assert.equal(synced.syncedCount, OTHERS + 7);
    // The next report changes the row of what was decided since then, and adds none twice.
    await ok("approvals.request.decide", { id: waiting.id, decision: "approved" }, grace);
    await ok("approvals.reporting.sync", { templateId: template.id }, ada);
    const { records } = await ok<{ records: { values: Record<string, unknown> }[] }>("office.base.read", { id: report.id, table: synced.tableId, limit: 1000 }, ada);
    const rows = new Map(records.map(({ values }) => [values["Approval ID"], values.Status]));
    assert.deepEqual([records.length, rows.size], [OTHERS + 7, OTHERS + 7]);
    assert.deepEqual([rows.get(waiting.id), rows.get("other-0000"), rows.get("past-0")], ["approved", "pending", "approved"]);
    const saved = await ok<ApprovalTemplateView>("approvals.template.update", { id: template.id, expectedRevision: updatedAt, description: "Anything above 100" }, ada);
    assert.deepEqual([saved.reportingBaseFileId, saved.reportingBaseTableId], [report.id, synced.tableId]);
    // Another administrator's edit since then is still refused.
    const stale = await api.capability("approvals.template.update", { id: template.id, expectedRevision: updatedAt, description: "Another" }, ada);
    assert.equal(stale.status, 409, JSON.stringify(stale.body));
  });
});
