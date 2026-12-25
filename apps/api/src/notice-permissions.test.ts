import assert from "node:assert/strict";
import { test } from "node:test";
import type { NoticeView } from "@open-workspace/core/notification";
import { EVENTS, type Events } from "@open-workspace/server-core/events";
import type { ServerModule } from "@open-workspace/server-core/module";
import { NOTIFICATIONS, type Notifications } from "@open-workspace/server-core/notifications";
import { TASKS, type Tasks } from "@open-workspace/server-core/tasks";
import { installed } from "./modules.ts";
import { accountsServerOn, type Headers } from "./testing.ts";

for (const engine of ["sqlite", "postgres"] as const) test(engine + ": queued notices stop on membership changes before and during delivery", async t => {
  let tasks!: Tasks, events!: Events, notifications!: Notifications;
  const probe: ServerModule = {
    manifest: { id: "noticeprobe", version: "1", platform: 1, testing: true, requires: [TASKS, EVENTS, NOTIFICATIONS] },
    start(_host, services) {
      tasks = services.get(TASKS);
      events = services.get(EVENTS);
      notifications = services.get(NOTIFICATIONS);
      return {};
    },
  };
  const site = await accountsServerOn(t, engine, {
    WORKSPACE_TESTING: "1", WORKSPACE_MODULES: "files,drive,admin,authorization,organization,notifications,noticeprobe",
  }, [...installed, probe]);
  const owner = await site.person("ada", "owner");
  let sender = await site.person("grace", "admin");
  const reader = await site.person("zoe", "member");
  const ok = async (id: string, input: object, who: Headers = owner) => {
    const answer = await site.capability(id, input, who);
    assert.equal(answer.status, 200, id + " " + JSON.stringify(answer.body));
    return answer.body;
  };
  const deliver = async () => {
    await tasks.tick();
    await tasks.idle();
  };
  const draft = { audience: { kind: "organization" }, title: "Friday", text: "Work from home", channels: ["bell"] };
  const send = async () => {
    const { id, submission, digest } = await ok("notifications.notice.preview", draft, sender);
    assert.ok(id);
    assert.deepEqual((await ok("notifications.notice.list", { id }, sender)).notices, []);
    assert.equal((await site.capability("notifications.notice.send", { ...draft, text: "Changed", expectedReview: digest }, {
      ...sender, "idempotency-key": submission,
    })).status, 409);
    const notice = await ok("notifications.notice.send", { ...draft, expectedReview: digest }, { ...sender, "idempotency-key": submission });
    assert.equal(notice.state, "sending");
    assert.equal(notice.id, id);
    assert.deepEqual((await ok("notifications.notice.list", { id }, sender)).notices, [notice]);
    assert.deepEqual((await ok("notifications.notice.list", { id }, owner)).notices, []);
    assert.equal((await site.capability("notifications.notice.list", { id }, reader)).status, 403);
    return notice.id;
  };
  const failed = async (id: string, count: number) => {
    const { notices } = await ok("notifications.notice.list", {});
    const notice = (notices as NoticeView[]).find(entry => entry.id === id);
    assert.equal(notice?.state, "failed", JSON.stringify(notice));
    assert.equal(notice.recipients ?? 0, count);
    const inbox = await ok("notifications.notification.list", { app: "notices" }, reader);
    assert.deepEqual(inbox.notifications, []);
  };
  const demote = () => ok("organization.member.update", { userId: "grace", role: "member" });
  const changed = await send();
  await site.person("newcomer", "member");
  await deliver();
  await failed(changed, 0);

  const demoted = await send();
  assert.notEqual(demoted, changed);
  const earlier = await ok("notifications.notice.list", { id: changed }, sender);
  assert.deepEqual(earlier.notices.map((item: NoticeView) => [item.id, item.state]), [[changed, "failed"]]);
  await demote();
  await deliver();
  await failed(demoted, 0);
  assert.equal((await site.capability("notifications.notice.list", { id: demoted }, sender)).status, 403);
  assert.equal((await site.capability("notifications.notice.preview", draft, sender)).status, 403);
  await ok("organization.member.update", { userId: "grace", role: "admin" });

  const suspended = await send();
  await ok("organization.member.update", { userId: "grace", state: "suspended" });
  await deliver();
  for (let i = 0; i < 10; i++) {
    await events.dispatch();
    await deliver();
    const { notices } = await ok("notifications.notice.list", {});
    if (notices.find((entry: NoticeView) => entry.id === suspended)?.state === "failed") break;
  }
  await failed(suspended, 0);

  // Suspend invalidates the session. A fresh session cannot rely on the old approval.
  await ok("organization.member.update", { userId: "grace", state: "active" });
  sender = await site.person("grace", "admin");
  for (let i = 0; i < 198; i++) {
    const id = "person-" + i;
    await site.database.accounts.putUser({ id, name: id }, Date.now(), true);
    await site.database.organization.putMember("default", id, "member", "active", "test", Date.now());
  }
  const partial = await send();
  const notify = notifications.notify.bind(notifications);
  const batches: number[] = [];
  t.mock.method(notifications, "notify", async (...args: Parameters<Notifications["notify"]>) => {
    const result = await notify(...args);
    if (args[1].app === "notices") {
      batches.push(result.told.length);
      if (batches.length === 1) await demote();
    }
    return result;
  });
  await deliver();
  assert.deepEqual(batches, [200]);
  await failed(partial, 200);
  const inbox = await ok("notifications.notification.list", { app: "notices" });
  assert.equal(inbox.notifications.length, 1);
});
