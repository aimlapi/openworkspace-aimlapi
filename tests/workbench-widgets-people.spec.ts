import { spawn, type ChildProcess } from "node:child_process";
import { createInterface } from "node:readline";
import { expect, test, type Page } from "@playwright/test";
import type { Desk } from "../platform/core/src/desk";
import { call, closeAccounts, prepareAccounts, sessionUserId, visit } from "./support/accounts";

// What other people send a person, answered in the widgets of the Workbench desk: messages and mail.
async function arrange(page: Page, ...widgets: [string, string][]) {
  const { version: expectedVersion } = await call<Desk>(page, "workbench.desk.get");
  await call(page, "workbench.desk.update", { widgets: widgets.map(([widget, size]) => ({ widget, size })), expectedVersion });
  await visit(page, "#/workbench?view=desk");
}
async function everyones(page: Page) {
  const { version: expectedVersion, isDefault } = await call<Desk>(page, "workbench.desk.get");
  if (!isDefault) await call(page, "workbench.desk.restore", { version: 0, expectedVersion });
}
const tile = (page: Page, id: string) => page.locator(`[data-widget="${id}"]`);
const undo = (page: Page) => page.getByRole("button", { name: "Undo", exact: true }).click();

test("a message is answered and marked as read in the chat tile, and both can be undone", async ({ browser }) => {
  const accounts = await prepareAccounts(browser, "Ada Lovelace", "Grace Hopper");
  const [, ada, grace] = accounts;
  const stamp = Date.now();
  type Message = { id: string; text: string; removed?: boolean };
  type Conversation = { id: string; unread: number };
  try {
    const { id: conversation } = await call<Conversation>(ada, "chat.conversation.create", { kind: "direct", people: [await sessionUserId(grace)] });
    const said = async () => (await call<{ messages: Message[] }>(grace, "chat.message.list", { conversation, limit: 10 })).messages.filter(({ removed }) => !removed).map(({ text }) => text);
    const unread = async () => (await call<Conversation[]>(ada, "chat.conversation.list", { limit: 50 })).find(({ id }) => id === conversation)!.unread;
    const asked = `Which features make the cut? ${stamp}`, answer = `The first two. ${stamp}`;
    await call(grace, "chat.message.send", { conversation, text: asked });
    await arrange(ada, ["chat.messages", "medium"]);
    const chat = tile(ada, "chat.messages");

    await chat.getByRole("button", { name: "Mark Grace Hopper as read" }).click();
    await expect.poll(unread).toBe(0);
    await undo(ada);
    await expect.poll(unread).toBeGreaterThan(0);

    await chat.getByRole("button", { name: asked }).click();
    await chat.getByRole("textbox", { name: "Reply to Grace Hopper" }).fill(answer);
    await ada.keyboard.press("Enter");
    await expect.poll(said).toContain(answer);
    await undo(ada);
    await expect.poll(said).not.toContain(answer);
    // What was taken back stands in the line again, to be put right.
    await expect(chat.getByRole("textbox", { name: "Reply to Grace Hopper" })).toHaveValue(answer);
    await chat.getByRole("link", { name: /Grace Hopper/ }).first().click();
    await expect(ada).toHaveURL(new RegExp(`#/chat/.*${conversation.replace(/[^\w-]/g, ".")}|#/chat/`));
  } finally {
    await everyones(ada).catch(() => {});
    await closeAccounts(accounts);
  }
});

test("a letter is put away, brought back and answered in the mail tile", async ({ browser }) => {
  test.setTimeout(120_000);
  const accounts = await prepareAccounts(browser, "Ada Lovelace");
  const [hedy, ada] = accounts;
  const subject = "Two questions about your offer " + Date.now();
  const mailbox = "grace@imap.test";
  const allowed = async (value: string[]) => {
    const settings = await call<{ key: string; own?: { version: number } }[]>(hedy, "admin.setting.list", { scope: "organization" });
    await call(hedy, "admin.setting.change", { key: "mail.imap.servers", value, expectedVersion: settings.find(({ key }) => key === "mail.imap.servers")?.own?.version ?? 0 });
  };
  let child: ChildProcess | undefined;
  try {
    // The stand-in for a mail server people already have, as in tests/mail.spec.ts.
    child = spawn(process.execPath, ["tests/support/mail-providers.mjs"], { env: { ...process.env, PORT: "0" }, stdio: ["ignore", "pipe", "inherit"] });
    const line = await new Promise<string>(resolve => createInterface({ input: child!.stdout! }).once("line", resolve));
    const { http, imap, smtp } = JSON.parse(line.slice(line.indexOf("{"))) as { http: string; imap: number; smtp: number };
    await fetch(`${http}/control/deliver`, {
      method: "POST", headers: { "content-type": "application/json" },
      body: JSON.stringify({ provider: "imap", to: mailbox, from: "buying@example.com", subject, text: "Can we pay in two parts?" }),
    });
    await allowed(["127.0.0.1"]);
    const at = (port: number) => ({ host: "127.0.0.1", port, security: "none" });
    await call(ada, "mail.account.imap.add", { address: mailbox, password: "imap-app-password", imap: at(imap), smtp: at(smtp) });
    const letters = async (folder: string) => (await call<{ messages: { subject: string; unread: boolean }[] }>(ada, "mail.message.search", { mailbox, folder })).messages.filter(message => message.subject === subject);

    await arrange(ada, ["mail.inbox", "small"]);
    const mail = tile(ada, "mail.inbox");
    await expect(mail.getByRole("link", { name: subject })).toBeVisible({ timeout: 15_000 });
    // What can be done with the letter shows when the hand or the keyboard comes to it.
    await mail.hover();
    await mail.getByRole("button", { name: `Archive ${subject}` }).click();
    await expect.poll(async () => (await letters("inbox")).length).toBe(0);
    await undo(ada);
    await expect.poll(async () => (await letters("inbox")).length).toBe(1);

    await mail.hover();
    await mail.getByRole("button", { name: "Reply to buying@example.com" }).click();
    const field = mail.getByRole("textbox", { name: "Reply to buying@example.com" });
    await field.fill("Yes, two parts are fine.");
    await mail.getByRole("button", { name: "Send reply" }).click();
    await expect(ada.getByText("Reply sent to buying@example.com")).toBeVisible();
    // Held back for a moment, so that it can still be taken back with its words kept.
    await undo(ada);
    await expect(field).toHaveValue("Yes, two parts are fine.");
    await mail.getByRole("button", { name: "Cancel" }).click();
    await expect.poll(async () => (await letters("inbox"))[0]?.unread).toBe(true);
  } finally {
    await everyones(ada).catch(() => {});
    await call(ada, "mail.account.remove", { address: mailbox }).catch(() => {});
    await allowed([]).catch(() => {});
    child?.kill();
    await closeAccounts(accounts);
  }
});
