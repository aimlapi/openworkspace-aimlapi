import assert from "node:assert/strict";
import test from "node:test";
import type { ExecutionContext } from "@open-workspace/core/context";
import { MAX_DESK_WIDGETS, type Desk, type WidgetDeclaration } from "@open-workspace/core/desk";
import type { WorkspaceError } from "@open-workspace/core/errors";
import { memoryConfig } from "@open-workspace/server-core/config/memory";
import { organizationSettings } from "@open-workspace/server-core/config/platform";
import { sealedSecrets } from "@open-workspace/server-core/config/secrets";
import { createConfiguration } from "@open-workspace/server-core/config/service";
import { deskCapabilities, deskChanged, deskSetting, defaultDesk } from "./desk.ts";

const ada: ExecutionContext = {
  workspace: "acme", role: "member", actor: { id: "ada", kind: "person", name: "Ada" }, scopes: ["read", "write"], channel: "http", requestId: "one",
};
const rhythm: WidgetDeclaration = { id: "workbench.rhythm", label: "Work rhythm", description: "Twelve weeks.", general: true, sizes: ["small", "medium"], first: "medium" };
const agenda: WidgetDeclaration = { id: "calendar.agenda", label: "Calendar", description: "The day.", sizes: ["icon", "small", "medium", "large", "xlarge"], first: "small" };

function fixture() {
  const repository = memoryConfig();
  const published: { type: string; data: unknown; subject?: string; actor: string }[] = [];
  const configuration = createConfiguration({
    definitions: [deskSetting, ...organizationSettings], repository, secrets: sealedSecrets(repository, Buffer.alloc(32)), deployment: { values: new Map(), unknown: [] },
  });
  const server = (widgets: { module: string; widget: WidgetDeclaration }[]) => {
    const capabilities = deskCapabilities({
      configuration, widgets,
      events: { publish: async (context, type, data, about) => { published.push({ type, data, subject: about?.subject, actor: context.actor.id }); return undefined as never; } },
    });
    return (verb: "get" | "update" | "restore", input: object = {}, context = ada) =>
      capabilities.find(({ definition }) => definition.id === "workbench.desk." + verb)!.run(input as Record<string, unknown>, context) as Promise<Desk>;
  };
  const both = [{ module: "workbench", widget: rhythm }, { module: "calendar", widget: agenda }];
  return { call: server(both), server, both, published, configuration };
}
const refused = (code: string, pattern?: RegExp) => (error: WorkspaceError) => error.code === code && (!pattern || pattern.test(error.message));

test("everyone begins with the default desk and sees what can be added", async () => {
  const { call, published } = fixture();
  assert.deepEqual(await call("get"), { widgets: defaultDesk, version: 0, isDefault: true, available: [rhythm, agenda] });
  assert.deepEqual(published, []);
});

test("an arrangement keeps its order and sizes, and tells the person's other pages", async () => {
  const { call, published } = fixture();
  const widgets = [{ widget: "calendar.agenda", size: "large" }, { widget: "workbench.rhythm", size: "small" }];
  const saved = await call("update", { widgets, expectedVersion: 0 });
  assert.deepEqual([saved.widgets, saved.version, saved.isDefault], [widgets, 1, false]);
  assert.deepEqual(await call("get"), saved);
  assert.deepEqual(published, [{ type: deskChanged.type, data: { version: 1 }, subject: "ada", actor: "ada" }]);
  // The same call again, as a program repeats one whose answer it lost, changes and tells nothing.
  assert.deepEqual(await call("update", { widgets, expectedVersion: 0 }), saved);
  assert.equal(published.length, 1);
});

test("arranging the default desk as it is makes it the person's own", async () => {
  const { call } = fixture();
  const saved = await call("update", { widgets: defaultDesk, expectedVersion: 0 });
  assert.deepEqual([saved.version, saved.isDefault], [1, false]);
});

test("a window that read an older desk is refused with the current version", async () => {
  const { call } = fixture();
  await call("update", { widgets: [{ widget: "calendar.agenda", size: "small" }], expectedVersion: 0 });
  await assert.rejects(call("update", { widgets: [], expectedVersion: 0 }), (error: WorkspaceError) => {
    assert.equal(error.code, "conflict");
    assert.deepEqual(error.toBody().detail, { version: 1 });
    assert.deepEqual(error.toBody().hintCapabilities, ["workbench.desk.get"]);
    return true;
  });
  assert.equal((await call("get")).widgets.length, 1);
});

test("a desk belongs to one person in one organization", async () => {
  const { call } = fixture();
  await call("update", { widgets: [], expectedVersion: 0 });
  assert.equal((await call("get", {}, { ...ada, actor: { id: "grace", kind: "person", name: "Grace" } })).isDefault, true);
  assert.equal((await call("get", {}, { ...ada, workspace: "other" })).isDefault, true);
  const program: ExecutionContext = { ...ada, actor: { id: "robot", kind: "service", name: "Robot" } };
  for (const verb of ["get", "update", "restore"] as const) {
    await assert.rejects(call(verb, { widgets: [], expectedVersion: 0, version: 1 }, program), refused("forbidden"));
  }
});

test("a restore returns to an earlier desk or to the default, and can itself be undone", async () => {
  const { call, published } = fixture();
  const first = [{ widget: "calendar.agenda", size: "small" }];
  await call("update", { widgets: first, expectedVersion: 0 });
  await call("update", { widgets: [], expectedVersion: 1 });
  const back = await call("restore", { version: 1, expectedVersion: 2 });
  assert.deepEqual([back.widgets, back.version], [first, 3]);
  const cleared = await call("restore", { version: 0, expectedVersion: 3 });
  assert.deepEqual([cleared.widgets, cleared.version, cleared.isDefault], [defaultDesk, 4, true]);
  assert.deepEqual((await call("restore", { version: 3, expectedVersion: 4 })).widgets, first);
  // The default is itself a version one can go back to.
  assert.equal((await call("restore", { version: 4, expectedVersion: 5 })).isDefault, true);
  assert.deepEqual(published.map(({ data }) => (data as { version: number }).version), [1, 2, 3, 4, 5, 6]);
  await assert.rejects(call("restore", { version: 99, expectedVersion: 6 }), refused("not_found"));
  await assert.rejects(call("restore", { version: 1, expectedVersion: 2 }), refused("conflict"));
});

test("a widget keeps its place while its app is off or gone", async () => {
  const { call, server, both, configuration } = fixture();
  const widgets = [{ widget: "calendar.agenda", size: "large" }, { widget: "workbench.rhythm", size: "small" }];
  await call("update", { widgets, expectedVersion: 0 });
  await configuration.change("workspace.servicesOff", "organization", { organization: "acme" }, { value: ["calendar"], expectedVersion: 0, actor: "ada" });
  const off = await call("get");
  assert.deepEqual([off.widgets, off.available], [widgets, [rhythm]]);
  // Moving the others keeps it, on a server that has the module and on one that does not.
  const without = server(both.slice(0, 1));
  const moved = [widgets[1], widgets[0]];
  assert.deepEqual((await without("update", { widgets: moved, expectedVersion: 1 })).widgets, moved);
  await configuration.change("workspace.servicesOff", "organization", { organization: "acme" }, { value: [], expectedVersion: 1, actor: "ada" });
  const again = await call("get");
  assert.deepEqual([again.widgets, again.available], [moved, [rhythm, agenda]]);
  // Once removed it cannot be added where nothing offers it.
  await without("update", { widgets: [widgets[1]], expectedVersion: 2 });
  await assert.rejects(without("update", { widgets, expectedVersion: 3 }), refused("invalid_input", /no widget calendar\.agenda/));
});

test("a size a widget no longer offers becomes the one it is added with", async () => {
  const { call, server } = fixture();
  await call("update", { widgets: [{ widget: "calendar.agenda", size: "xlarge" }], expectedVersion: 0 });
  const later = server([{ module: "calendar", widget: { ...agenda, sizes: ["small", "medium"] } }]);
  assert.deepEqual((await later("get")).widgets, [{ widget: "calendar.agenda", size: "small" }]);
});

test("a desk that is not one is refused", async () => {
  const { call } = fixture();
  const update = (...widgets: unknown[]) => call("update", { widgets, expectedVersion: 0 });
  await assert.rejects(update({ widget: "workbench.rhythm", size: "xlarge" }), refused("invalid_input", /small, medium/));
  await assert.rejects(update({ widget: "workbench.rhythm", size: "huge" }), refused("invalid_input"));
  await assert.rejects(update({ widget: "workbench.rhythm", size: "small" }, { widget: "workbench.rhythm", size: "medium" }), refused("invalid_input", /twice/));
  await assert.rejects(update({ widget: "nothing.here", size: "small" }), refused("invalid_input", /no widget/));
  await assert.rejects(update({ widget: "javascript:alert(1)", size: "small" }), refused("invalid_input"));
  await assert.rejects(update(null), refused("invalid_input"));
  await assert.rejects(update(...Array.from({ length: MAX_DESK_WIDGETS + 1 }, (_, i) => ({ widget: "app.w" + i, size: "small" }))), refused("invalid_input", /at most 40/));
  assert.equal((await call("get")).version, 0);
});
