import { readFile } from "node:fs/promises";
import { readZipArchive } from "../platform/server-core/src/data-export.ts";
import { expect, test, type Locator, type Page } from "@playwright/test";
import type { ApprovalStarterTemplate } from "../platform/core/src/approvals.ts";
import { routes } from "../platform/core/src/api.ts";
import { makeMinimalPdf } from "./support/pdf";
import { accountRoutes } from "../platform/core/src/accounts.ts";
import { CORE, freshServer, makeAdministrator, skipStarterPack } from "./support/first-run";
import { turnOnWithDefaults } from "./support/features";
import { startModelStub, STUB_KEY } from "./support/model-stub.mjs";
import { captureApproval, expectBeside, expectReview } from "./support/approval-layout";

async function postCap<T = unknown>(page: Page, origin: string, id: string, input: object = {}): Promise<T> {
  const res = await page.request.post(`${origin}/workspace-api/capabilities/${id}`, {
    headers: { origin },
    data: input,
  });
  expect(res.ok(), `${id} failed (${res.status()}): ${await res.text()}`).toBe(true);
  return res.json() as Promise<T>;
}

async function joinMember(browser: Parameters<Parameters<typeof test>[1]>[0]["browser"], origin: string, inviteLink: string, name: string) {
  const ctx = await browser.newContext();
  const page = await ctx.newPage();
  const token = /#\/join\/([\w-]+)/.exec(inviteLink)![1];
  const created = await page.request.post(`${origin}${accountRoutes.create}`, {
    headers: { origin },
    data: { token, name, password: "copper lantern orchard river" },
  });
  expect(created.ok(), `account create failed: ${await created.text()}`).toBe(true);
  const session = await page.request.get(`${origin}/workspace-api/session`).then((r) => r.json());
  return { ctx, page, id: session.principal.user.id as string };
}

test("Approvals Hub E2E: publish Discover starter template, live pre-submit route preview, return & resubmit, approve, and zh-CN parity", async ({ browser, page }) => {
  test.setTimeout(180_000);
  const server = await freshServer(`${CORE},files,drive,office,exchange,automation,notifications,approvals`, "embedded");
  const extraContexts: Awaited<ReturnType<typeof browser.newContext>>[] = [];
  try {
    // 1. Admin Ada sets up workspace and invites Grace (requester) and Linus (manager)
    await page.goto(server.link);
    await makeAdministrator(page);
    await skipStarterPack(page);
    await expect(page.getByRole("heading", { name: "Your workspace is ready" })).toBeVisible();
    await page.getByRole("button", { name: "Open the workspace" }).click();

    const graceInvite = await postCap<{ link: string }>(page, server.origin, "organization.invitation.create", {
      email: "grace@example.com",
      role: "member",
      link: true,
    });
    const linusInvite = await postCap<{ link: string }>(page, server.origin, "organization.invitation.create", {
      email: "linus@example.com",
      role: "member",
      link: true,
    });
    const grace = await joinMember(browser, server.origin, graceInvite.link, "Grace Hopper");
    const linus = await joinMember(browser, server.origin, linusInvite.link, "Linus Torvalds");
    extraContexts.push(grace.ctx, linus.ctx);

    await postCap(page, server.origin, "organization.member.profile.update", {
      userId: grace.id,
      managerId: linus.id,
      title: "Staff Engineer",
    });

    // 2. Admin opens Templates, sees the 5 Discover starter templates, and publishes "Expense claim"
    await page.goto(`${server.origin}/#/approvals/templates`);
    await expect(page.getByRole("heading", { name: "Approval templates" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Discover starter templates" })).toBeVisible();
    await expect(page.locator(".ap-starter")).toHaveCount(5);

    const expenseStarterCard = page.locator(".ap-starter", { hasText: "Expense claim" });
    await expenseStarterCard.getByRole("button", { name: "Use & publish" }).click();
    await expect(page.getByText("Template version published.")).toBeVisible();
    await expect(page.locator(".ap-card", { hasText: "Expense claim" })).toContainText("v1");

    // 3. Grace opens Approvals Hub, clicks "New request", fills Expense claim, sees LIVE pre-submit route preview with Linus's name!
    await grace.page.goto(`${server.origin}/#/approvals`);
    await expect(grace.page.getByRole("heading", { name: "Awaiting me" })).toBeVisible();
    await grace.page.getByRole("button", { name: "Delegations", exact: true }).click();
    const delegations = grace.page.getByRole("dialog", { name: "Approval delegations" });
    await captureApproval(grace.page, "approval-delegation-desktop", delegations);
    await grace.page.setViewportSize({ width: 375, height: 812 });
    const agentTab = delegations.getByRole("button", { name: /Personal agent/ });
    await agentTab.click();
    await expect(agentTab).toHaveAttribute("aria-pressed", "true");
    await captureApproval(grace.page, "approval-delegation-phone", delegations.locator(".ap-modal-body"));
    await grace.page.keyboard.press("Escape");
    await expect(delegations).toBeHidden();
    await grace.page.setViewportSize({ width: 1440, height: 900 });
    await grace.page.getByRole("button", { name: "New request" }).first().click();

    const modal = grace.page.getByRole("dialog", { name: "New approval request" });
    await expect(modal.getByRole("heading", { name: "New approval request" })).toBeVisible();
    await modal.getByLabel(/Expense title/).fill("Q4 Customer Visit");
    const lineRow = modal.locator(".ap-line-row").first();
    await lineRow.getByLabel("Description").fill("Flight ticket");
    await lineRow.getByLabel("Category").fill("Travel");
    await lineRow.getByLabel("Amount").fill("4200");

    const preview = modal.locator(".ap-modal-grid > aside");
    const form = modal.locator(".ap-modal-grid > .ap-form");
    const submit = modal.getByRole("button", { name: "Submit request" });
    await expect(preview).toContainText("Linus Torvalds");
    await expectBeside(form, preview);
    await captureApproval(grace.page, "approval-form-desktop", modal.locator(".ap-modal-grid"));

    await grace.page.setViewportSize({ width: 375, height: 812 });
    await expect(modal).toHaveCSS("width", "375px");
    await expect(lineRow.getByLabel("Amount")).toHaveValue("4200");
    await expect(submit).toBeInViewport({ ratio: 1 });
    await captureApproval(grace.page, "approval-form-phone", modal.locator(".ap-modal-grid"));
    await modal.getByRole("button", { name: "Approval route preview" }).click();
    await expect(preview).toBeFocused();
    const formBox = (await form.boundingBox())!;
    expect((await preview.boundingBox())!.y).toBeGreaterThanOrEqual(formBox.y + formBox.height - 1);
    await expect(submit).toBeInViewport({ ratio: 1 });
    await captureApproval(grace.page, "approval-route-phone", preview);
    const fields = await lineRow.locator("label").evaluateAll(labels => labels.map(label => label.getBoundingClientRect().width));
    expect(fields).toHaveLength(4);
    expect(Math.min(...fields)).toBeGreaterThanOrEqual(130);
    await grace.page.setViewportSize({ width: 1440, height: 900 });

    const { templates } = await postCap<{ templates: { id: string; slug: string }[] }>(
      grace.page, server.origin, "approvals.template.list", { status: "published" },
    );
    const templateId = templates.find(item => item.slug === "expense-claim")!.id;
    for (const title of ["Airfare estimate", "Hotel reservation"]) {
      const prior = await postCap<{ id: string }>(grace.page, server.origin, "approvals.request.create", {
        templateId, title, formValues: { title, currency: "USD", items: [{ description: title, category: "Travel", amount: 300 }] },
      });
      await postCap(linus.page, server.origin, "approvals.request.decide", { id: prior.id, decision: "approved" });
    }
    async function sharedFile(kind: string, name: string) {
      const created = await grace.page.request.post(server.origin + "/workspace-api/files", {
        headers: { origin: server.origin }, data: { kind, name, parentId: null },
      });
      expect(created.status(), await created.text()).toBe(201);
      const { id } = await created.json();
      await postCap(grace.page, server.origin, "drive.access.grant", { id, subject: { kind: "user", id: linus.id }, role: "viewer" });
      return id as string;
    }
    const attachments = [await sharedFile("doc", "Visit itinerary"), await sharedFile("sheet", "Visit expenses")];
    await postCap(grace.page, server.origin, "office.doc.write", {
      id: attachments[0], text: "Customer visit itinerary\n\n09:00  Product workshop\n11:30  Customer feedback session\n14:00  Implementation review\n16:30  Next steps and owners",
    });
    await postCap(grace.page, server.origin, "office.sheet.write", {
      id: attachments[1], cell: "A1", rows: [["Item", "Estimate", "Actual"], ["Flight", 4200, 3800], ["Hotel", 300, 280]],
    });
    await postCap(grace.page, server.origin, "office.sheet.write", {
      id: attachments[1], cell: "AA65", rows: [["Final reconciliation"]],
    });
    const links = grace.page.getByRole("dialog", { name: "Link approvals" });
    async function attachAndOpenLinks(dialog: Locator) {
      await dialog.getByRole("button", { name: "Attach files" }).click();
      const picker = grace.page.locator(".fp-dialog");
      await picker.getByRole("searchbox").fill("Visit");
      await picker.getByRole("option", { name: /Visit itinerary/ }).click();
      await picker.getByRole("option", { name: /Visit expenses/ }).click();
      await picker.getByRole("button", { name: "Select", exact: true }).click();
      await dialog.getByRole("button", { name: "Link approvals" }).click();
    }
    await attachAndOpenLinks(modal);
    await links.getByText("Airfare estimate").click();
    await links.getByText("Hotel reservation").click();
    const options = links.locator(".am-options label:has(:checked)");
    await expect(options).toHaveCount(2);
    const firstOption = (await options.first().boundingBox())!;
    expect((await options.last().boundingBox())!.y).toBeGreaterThanOrEqual(firstOption.y + firstOption.height + 8);
    await links.getByRole("button", { name: "Filters" }).click();
    await links.getByLabel("Status").selectOption("approved");
    await expect(options).toHaveCount(2);
    await links.getByLabel("Template").selectOption(templateId);
    await links.locator('input[type="date"]').first().fill("2020-01-01");
    await expect(options).toHaveCount(2);
    await captureApproval(grace.page, "approval-search-desktop", links);
    await grace.page.setViewportSize({ width: 375, height: 812 });
    await captureApproval(grace.page, "approval-search-phone", links);
    await links.getByRole("button", { name: "Clear filters" }).click();
    await links.getByRole("button", { name: "Filters", exact: true }).click();
    await links.getByRole("button", { name: "Preview Hotel reservation" }).click();
    const beforeAdding = grace.page.locator(".am-linked");
    await expect(beforeAdding).toContainText("300");
    await beforeAdding.getByRole("button", { name: "Close" }).click();
    await expect(options).toHaveCount(2);
    await grace.page.setViewportSize({ width: 1440, height: 900 });
    await captureApproval(grace.page, "approval-picker-desktop", links);
    await grace.page.setViewportSize({ width: 375, height: 812 });
    await expect.poll(() => options.evaluateAll(([first, second]) =>
      second.getBoundingClientRect().top - first.getBoundingClientRect().bottom
    )).toBeGreaterThanOrEqual(8);
    await captureApproval(grace.page, "approval-picker-phone", links);
    await links.getByRole("button", { name: "Add selected (2)" }).click();
    const materials = modal.locator(".am-materials");
    await expect(materials.locator(".am-preview")).toHaveCount(4);
    await materials.evaluate(node => node.scrollIntoView({ block: "center" }));
    await captureApproval(grace.page, "approval-materials-phone", materials);
    await grace.page.setViewportSize({ width: 1440, height: 900 });
    await materials.evaluate(node => node.scrollIntoView({ block: "center" }));
    await captureApproval(grace.page, "approval-materials-desktop", materials);

    // Pre-submit route preview MUST resolve server-computed total & approver name BEFORE submit!
    await expect(modal).toContainText("Server-computed total: $4,200.00");
    await expect(modal).toContainText("Linus Torvalds");
    await submit.click();

    // Lands on request detail page showing chain & pending status
    await expect(grace.page.getByRole("heading", { name: "Q4 Customer Visit" })).toBeVisible();
    await expect(grace.page.locator(".ap-step-active")).toContainText("Linus Torvalds");
    const requestUrl = grace.page.url();

    // 4. Linus sees the pending approval in "Awaiting me", opens it, runs Secretary Summary, and Returns for changes
    // During working hours the request's own notification can cover the reading pane actions.
    await postCap(linus.page, server.origin, "notifications.attention.preferences.update", { pausedUntil: Date.now() + test.info().timeout });
    await linus.page.setViewportSize({ width: 375, height: 812 });
    await linus.page.goto(`${server.origin}/#/approvals`);
    const filters = linus.page.getByRole("button", { name: "Filters", exact: true });
    await expect(filters).toHaveAttribute("aria-expanded", "false");
    await filters.click();
    await expect(linus.page.locator(".ap-filters")).toBeVisible();
    await filters.click();
    await expect(linus.page.locator(".ap-filters")).toBeHidden();
    await linus.page.setViewportSize({ width: 1440, height: 900 });
    await expect(linus.page.getByRole("link", { name: "Q4 Customer Visit" })).toBeVisible();
    await linus.page.getByRole("link", { name: "Q4 Customer Visit" }).click();
    await expect(linus.page.getByRole("heading", { name: "Q4 Customer Visit" })).toBeVisible();

    const queue = linus.page.locator(".ap-queue");
    const pane = linus.page.locator(".ap-reading-pane");
    await expectBeside(queue, pane);
    await expect(queue.locator('[aria-current="page"]')).toContainText("Q4 Customer Visit");
    await expect(pane.getByRole("button", { name: "Approve", exact: true })).toHaveCount(1);
    await expect(pane.locator(".am-preview")).toHaveCount(4);
    await expect(pane.getByRole("button", { name: "Secretary summary" })).toBeHidden();
    const linked = linus.page.locator(".am-linked");
    await captureApproval(linus.page, "approval-detail-desktop", pane);
    await pane.getByRole("button", { name: "Hotel reservation", exact: true }).click();
    await expect(linked).toContainText("300");
    await captureApproval(linus.page, "approval-linked-desktop", linked);
    await linked.getByRole("button", { name: "Close" }).click();
    // A later edit must change neither the approved evidence nor its portable ZIP entry.
    await postCap(grace.page, server.origin, "office.sheet.write", {
      id: attachments[1], cell: "AA65", rows: [["After submission"]],
    });
    const archive = linus.page.waitForEvent("download");
    await pane.getByRole("button", { name: "Download ZIP (2)" }).click();
    const download = await archive;
    expect(download.suggestedFilename()).toMatch(/\.zip$/);
    expect(await download.failure()).toBeNull();
    const entries = readZipArchive(await readFile(await download.path()));
    expect(entries.size).toBe(2);
    expect(entries.get("1 - Visit itinerary.univer.json")?.toString()).toContain("Customer visit itinerary");
    expect(entries.get("2 - Visit expenses.univer.json")?.toString()).toContain("Final reconciliation");
    expect(entries.get("2 - Visit expenses.univer.json")?.toString()).not.toContain("After submission");
    await postCap(grace.page, server.origin, "office.sheet.write", {
      id: attachments[1], cell: "AA65", rows: [["Final reconciliation"]],
    });
    await linus.page.evaluate(() => window.scrollTo(0, 0));
    await linus.page.setViewportSize({ width: 375, height: 812 });
    await expect(queue).toBeHidden();
    await expect(pane.getByRole("button", { name: "Secretary summary" })).toBeHidden();
    await expect(pane.getByRole("button", { name: "Approve", exact: true })).toBeInViewport();
    await captureApproval(linus.page, "approval-detail-phone", pane);
    await pane.getByRole("button", { name: "Hotel reservation", exact: true }).click();
    await expect(linked).toContainText("300");
    await captureApproval(linus.page, "approval-linked-phone", linked);
    await linked.getByRole("button", { name: "Close" }).click();
    await pane.getByRole("button", { name: "More actions" }).click();
    await expect(pane.getByRole("button", { name: "Secretary summary" })).toBeVisible();
    await captureApproval(linus.page, "approval-more-phone", pane);
    await pane.getByRole("button", { name: "Fewer actions" }).click();
    await pane.getByRole("button", { name: "Approval chain" }).click();
    await expect(pane.locator(".ap-detail-grid > aside")).toBeFocused();
    await linus.page.setViewportSize({ width: 1440, height: 900 });

    const originalReview = await linus.ctx.newPage();
    await originalReview.goto(requestUrl);
    await expect(originalReview.locator(".ap-step-active")).toBeVisible();
    await pane.getByRole("button", { name: "More actions" }).click();
    await captureApproval(linus.page, "approval-more-desktop", pane);
    await linus.page.getByRole("button", { name: "Secretary summary" }).click();
    await expect(linus.page.locator(".ap-secretary")).toContainText("4,200");
    await expect(linus.page.locator(".ap-secretary")).toContainText("person's decision");

    await linus.page.getByRole("button", { name: "Return for changes" }).click();
    await linus.page.getByLabel("Required changes").fill("Please lower airfare to 3,800");
    await linus.page.getByRole("button", { name: "Send back to submitter" }).click();
    await expect(linus.page.getByText("Request returned to submitter for revision.")).toBeVisible();

    // 5. Grace reloads, edits & resubmits, preserving returned history!
    await grace.page.reload();
    await expect(grace.page.getByRole("button", { name: "Edit and resubmit" })).toBeVisible();
    await grace.page.getByRole("button", { name: "Edit and resubmit" }).click();
    await grace.page.locator(".ap-line-row").first().getByLabel("Amount").fill("3800");
    await grace.page.getByLabel("Summary of changes").fill("Adjusted airfare to 3,800");
    await grace.page.getByRole("button", { name: "Resubmit request" }).click();
    await expect(grace.page.getByText("Request revised and resubmitted.")).toBeVisible();
    await expect(grace.page.getByText("Revision #1")).toBeVisible();

    // An open copy of the original must not sign off on a different amount after resubmission.
    await originalReview.locator(".ap-reading-pane").getByRole("button", { name: "Approve", exact: true }).click();
    await originalReview.getByRole("button", { name: "Confirm approval" }).click();
    await expect(originalReview.getByRole("alert")).toContainText("Review the latest details");
    await expect(originalReview.getByText("Revision #1")).toBeVisible();
    await originalReview.close();

    // 6. Linus reloads and approves the resubmitted request -> status becomes Approved!
    await linus.page.reload();
    const references = pane.locator(".am-materials");
    for (const name of ["Airfare estimate", "Hotel reservation", "Visit itinerary", "Visit expenses"]) {
      await expect(references.getByRole("button", { name, exact: true })).toBeVisible();
    }
    await pane.getByRole("button", { name: "Approve", exact: true }).click();
    await captureApproval(linus.page, "approval-confirm-desktop", linus.page.locator(".ow-confirm-action"));
    await linus.page.getByRole("button", { name: "Confirm approval" }).click();
    await expect(linus.page.getByText("Approval recorded.")).toBeVisible();
    await expect(linus.page.locator(".ap-pill-status-approved").first()).toBeVisible();

    // Drive keeps its primary version and shows the same supporting documents and restricted links.
    const report = await sharedFile("sheet", "Travel budget");
    await postCap(grace.page, server.origin, "office.sheet.write", {
      id: report, cell: "A1", rows: [["Expense", "Budget", "Actual"], ["Airfare", 4200, 3800], ["Lodging", 300, 280], ["Total", 4500, 4080]],
    });
    await postCap(grace.page, server.origin, "office.sheet.write", {
      id: report, sheet: "Receipts", cell: "A1", rows: [["Reference", "Amount"], ["Train", 140], ["Taxi", 60]],
    });
    await grace.page.goto(server.origin + "/#/files");
    await grace.page.getByRole("button", { name: "Actions for Travel budget" }).click();
    await grace.page.getByRole("menuitem", { name: "Request approval" }).click();
    const draft = grace.page.getByRole("dialog", { name: "Request file approval" });
    await draft.getByLabel("Select person").fill("Linus Torvalds");
    await draft.getByRole("option", { name: /Linus Torvalds/ }).click();
    await draft.getByLabel("Message for approvers").fill("Please check the final travel costs against the approved estimates.");
    await attachAndOpenLinks(draft);
    await links.getByRole("searchbox").fill("Airfare");
    await links.getByText("Airfare estimate").click();
    await links.getByRole("searchbox").fill("Hotel");
    await links.getByText("Hotel reservation").click();
    await links.getByRole("button", { name: "Add selected (2)" }).click();
    await expect(draft.locator(".am-row")).toHaveCount(4);
    await draft.locator(".am-materials").scrollIntoViewIfNeeded();
    await captureApproval(grace.page, "drive-materials-desktop", draft.locator("form"));
    await grace.page.setViewportSize({ width: 375, height: 812 });
    await draft.locator(".am-materials").evaluate(node => node.scrollIntoView({ block: "center" }));
    await captureApproval(grace.page, "drive-materials-phone", draft.locator("form"));
    await draft.getByRole("button", { name: "Send request" }).click();
    await expect(draft).toBeHidden();

    await postCap(grace.page, server.origin, "office.doc.write", { id: attachments[0], text: "Replacement itinerary" });
    await linus.page.goto(server.origin + "/#/shared");
    await linus.page.getByRole("button", { name: "Actions for Travel budget" }).click();
    await linus.page.getByRole("menuitem", { name: "Version history & approvals" }).click();
    async function verifyViewer(surface: Locator, id: string, marker: string) {
      const docVersion = await expectReview(surface);
      const result = await postCap<{ snapshot: unknown }>(linus.page, server.origin, "office.version.snapshot", { id, docVersion });
      expect(JSON.stringify(result.snapshot)).toContain(marker);
    }
    const review = linus.page.locator(".dr-review");
    const comment = review.getByLabel("Approval comment");
    await verifyViewer(review, report, "4080");
    const source = review.locator(".dr-review-source");
    const groups = review.locator(".am-group");
    await expect(source).toContainText("Main file");
    await expect(source).toContainText("Travel budget");
    await expect(review.locator(".am-preview")).toHaveCount(4);
    await expectBeside(groups.first(), groups.last());
    await comment.fill("Checked the itinerary and receipts");
    await expect(review.getByText("Receipts", { exact: true }).first()).toBeVisible();
    await captureApproval(linus.page, "drive-combined-desktop", review);
    const receipts = review.getByText("Receipts", { exact: true }).first();
    const previousColor = await receipts.evaluate(node => getComputedStyle(node).color);
    await receipts.click();
    await expect.poll(() => receipts.evaluate(node => getComputedStyle(node).color)).not.toBe(previousColor);
    await verifyViewer(review, report, "Reference");
    await captureApproval(linus.page, "drive-tabs-desktop", review);
    await review.locator(".am-materials").getByRole("button", { name: "Visit itinerary" }).click();
    await verifyViewer(review, attachments[0], "Product workshop");
    await expect(source).toContainText("Visit itinerary");
    await expect(review.locator(".am-materials").getByRole("button", { name: "Visit itinerary" })).toHaveAttribute("aria-current", "true");
    await captureApproval(linus.page, "drive-attachment-desktop", review);
    await review.getByRole("button", { name: "Next file" }).click();
    await expect(source).toContainText("Visit expenses");
    await expectReview(review);
    await review.getByRole("button", { name: "Full screen" }).click();
    const expanded = linus.page.locator(".dr-review-expanded");
    await verifyViewer(expanded, attachments[1], "Final reconciliation");
    await captureApproval(linus.page, "drive-full-desktop", expanded);
    await expanded.getByRole("button", { name: "Back to approval" }).click();
    await review.getByRole("button", { name: "Back to main file" }).click();
    await verifyViewer(review, report, "4080");
    await linus.page.setViewportSize({ width: 375, height: 812 });
    await review.getByRole("button", { name: "Approvals & version history" }).click();
    await review.locator(".am-materials").getByRole("button", { name: "Visit itinerary" }).click();
    await verifyViewer(expanded, attachments[0], "Product workshop");
    await captureApproval(linus.page, "drive-attachment-phone", expanded);
    await expanded.getByRole("button", { name: "Next file" }).click();
    await verifyViewer(expanded, attachments[1], "Final reconciliation");
    await captureApproval(linus.page, "drive-full-phone", expanded);
    await expanded.getByRole("button", { name: "Back to approval" }).click();
    await expect(comment).toHaveValue("Checked the itinerary and receipts");
    await expect(review.locator(".am-preview[aria-current]")).toHaveCount(0);
    const filesBox = (await groups.first().boundingBox())!;
    expect((await groups.last().boundingBox())!.y).toBeGreaterThanOrEqual(filesBox.y + filesBox.height + 8);
    await captureApproval(linus.page, "drive-combined-phone", review);
    await review.getByRole("button", { name: "Approve", exact: true }).click();
    await expect(linus.page.locator(".ow-confirm-action")).toContainText("Travel budget");
    await captureApproval(linus.page, "approval-confirm-phone", linus.page.locator(".ow-confirm-action"));
    await linus.page.getByRole("button", { name: "Confirm approval" }).click();
    await expect(review.getByRole("button", { name: "Approve", exact: true })).toHaveCount(0);

    // Recreate the mixed-language snapshot written by older Chinese starter packs.
    const { starters } = await postCap<{ starters: ApprovalStarterTemplate[] }>(page, server.origin, "approvals.template.starters");
    const leave = starters.find(item => item.slug === "leave-request")!;
    const template = await postCap<{ id: string }>(page, server.origin, "approvals.template.create", {
      slug: leave.slug, name: leave.nameZh, description: leave.descriptionZh, category: leave.category,
      formSchema: leave.formSchema, chainSpec: leave.chainSpec, specialCases: leave.specialCases, publish: true,
    });
    const original = await postCap<{ id: string }>(grace.page, server.origin, "approvals.request.create", {
      templateId: template.id, title: "年假申请", formValues: {
        leaveType: "Annual", days: 2, startDate: "2026-12-17", endDate: "2026-12-18", reason: "休假期间由 Pat 代为处理日常咨询。",
      },
    });

    const reviewerPrefs = await postCap<{ preferences: { uiLocale: { version: number } } }>(
      linus.page, server.origin, "localization.preferences.get", {},
    );
    await postCap(linus.page, server.origin, "localization.preferences.update", {
      changes: { uiLocale: { value: "zh-CN", expectedVersion: reviewerPrefs.preferences.uiLocale.version } },
    });
    await linus.page.reload();
    await expect(linus.page.locator("html")).toHaveAttribute("lang", "zh-CN");

    // A form without attachments or money needs no empty document pane.
    await linus.page.goto(server.origin + "/#/approvals/" + original.id);
    await expect(pane.getByText("休假期间由 Pat 代为处理日常咨询。")).toBeVisible();
    await expect(pane.locator(".am-materials")).toHaveCount(0);
    await captureApproval(linus.page, "approval-plain-phone", pane);
    await linus.page.setViewportSize({ width: 1440, height: 900 });
    await captureApproval(linus.page, "approval-plain-desktop", pane);

    // A custom non-financial request can be reviewed with its own document.
    const publication = await postCap<{ id: string }>(page, server.origin, "approvals.template.create", {
      slug: "release-review", name: "内容发布审批", category: "project", publish: true,
      formSchema: { fields: [
        { id: "scope", label: "发布范围", type: "short_text", required: true },
        { id: "notes", label: "发布说明", type: "paragraph" },
      ] },
      chainSpec: { nodes: [{ ...leave.chainSpec.nodes[0], label: "负责人审批" }] },
      specialCases: leave.specialCases,
    });
    const checklist = await sharedFile("doc", "发布检查清单");
    await postCap(grace.page, server.origin, "office.doc.write", {
      id: checklist, text: "帮助中心发布检查清单\n\n1. 核对桌面和手机上的操作步骤。\n2. 验证所有帮助链接与截图。\n3. 确认客服团队已收到更新通知。",
    });
    const release = await postCap<{ id: string }>(grace.page, server.origin, "approvals.request.create", {
      templateId: publication.id, title: "帮助中心新版发布", attachments: [{ fileId: checklist }],
      formValues: { scope: "中文帮助中心", notes: "更新新成员入门指南和常见问题，审核通过后发布。" },
    });
    await linus.page.goto(server.origin + "/#/approvals/" + release.id);
    const documentButton = pane.getByRole("button", { name: "发布检查清单" });
    await expect(documentButton).toBeVisible();
    await expect(queue.locator('[aria-current="page"]')).toContainText("帮助中心新版发布");
    await expect(pane).not.toContainText(/USD|费用明细|行程安排|关联审批单/);
    for (const [layout, width, height] of [["desktop", 1440, 900], ["phone", 375, 812]] as const) {
      await linus.page.setViewportSize({ width, height });
      await captureApproval(linus.page, "approval-release-" + layout, pane);
      await documentButton.click();
      await verifyViewer(expanded, checklist, "验证所有帮助链接与截图");
      await captureApproval(linus.page, "approval-document-" + layout, expanded);
      await expanded.getByRole("button", { name: "返回审批" }).click();
    }
    await pane.getByRole("button", { name: "同意", exact: true }).click();
    await expect(linus.page.locator(".ow-confirm-action")).toContainText("帮助中心新版发布");
    await linus.page.getByRole("button", { name: "确认同意", exact: true }).click();
    const next = pane.locator(".am-next");
    await expect(next).toContainText("年假申请");
    await captureApproval(linus.page, "approval-next-phone", pane);
    await linus.page.setViewportSize({ width: 1440, height: 900 });
    await captureApproval(linus.page, "approval-next-desktop", pane);
    await next.click();
    await expect(pane.getByRole("heading", { name: "年假申请" })).toBeVisible();
    await expect(pane.locator(".am-materials, .am-next, .ap-notice")).toHaveCount(0);

    // 7. Simplified Chinese (zh-CN) UI parity with zero missing translation keys
    const prefs = await postCap<{ preferences: { uiLocale: { version: number } } }>(
      page,
      server.origin,
      "localization.preferences.get",
      {},
    );
    await postCap(page, server.origin, "localization.preferences.update", {
      changes: { uiLocale: { value: "zh-CN", expectedVersion: prefs.preferences.uiLocale.version } },
    });
    await page.goto(`${server.origin}/#/approvals`);
    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("lang", "zh-CN");
    await expect(page.getByRole("heading", { name: "待我审批" })).toBeVisible();
    await expect(page.getByRole("button", { name: "发起审批" }).first()).toBeVisible();
    await page.goto(`${server.origin}/#/flows/approvals`);
    await expect(page.getByRole("heading", { name: "待我审批" })).toBeVisible();
    await expect(page.getByRole("button", { name: "发起审批" })).toHaveCount(0);
    await page.getByRole("link", { name: "打开审批中心" }).click();
    await page.getByRole("button", { name: "发起审批" }).first().click();
    const dialog = page.getByRole("dialog");
    await dialog.locator(".ap-choice").filter({ hasText: "请假申请" }).click();
    await expect(dialog.getByLabel(/请假类型/)).toHaveValue("Annual");
    await expect(dialog.getByLabel(/请假类型/).locator("option:checked")).toHaveText("年假");
    await expect(dialog).toContainText("直属主管审批");
    await expect(dialog).not.toContainText(/is required|Leave type|Direct manager|non-submitter/);
    await expect(dialog).not.toContainText("请填写“开始日期”");
    await dialog.getByLabel(/开始日期/).focus();
    await dialog.getByLabel(/总天数/).focus();
    await expect(dialog).toContainText("请填写“开始日期”");
    await captureApproval(page, "missing-date-desktop", dialog);
    await page.setViewportSize({ width: 390, height: 844 });
    await dialog.getByLabel(/开始日期/).scrollIntoViewIfNeeded();
    await captureApproval(page, "missing-date-phone", dialog);
    await page.setViewportSize({ width: 1440, height: 900 });
    await dialog.getByRole("button", { name: "取消" }).click();
    await expect(dialog).toHaveCount(0);
    await page.goto(`${server.origin}/#/approvals/${original.id}`);
    await expect(page.getByRole("heading", { name: "年假申请" })).toBeVisible();
    await expect(page.getByText("年假", { exact: true })).toBeVisible();
    await expect(page.locator(".ap-step-active")).toContainText("直属主管审批");
    await expect(page.getByText("休假期间由 Pat 代为处理日常咨询。", { exact: true })).toBeVisible();
    await page.goto(`${server.origin}/#/approvals/templates`);
    await expect(page.getByRole("heading", { name: "审批模板", exact: true })).toBeVisible();
    const savedLeave = page.locator(".ap-card").filter({ has: page.getByText("请假申请", { exact: true }) });
    await savedLeave.getByRole("button", { name: "编辑", exact: true }).click();
    await expect(page.getByText("长期请假升级审批", { exact: true })).toBeVisible();
    const designer = page.locator(".ap-designer");
    await expect(designer.locator('input[value="USD"]')).toHaveCount(0);
    await expect(designer.locator(".ap-field-settings select")).toBeHidden();
    await designer.getByRole("button", { name: "审批流程", exact: true }).click();
    await expect(designer.locator('[data-section="chain"]')).toBeFocused();
    const nav = designer.locator(".ap-designer-nav");
    const bar = page.locator(".ph-bar");
    await expect.poll(async () => (await nav.boundingBox())!.y).toBeGreaterThanOrEqual((await bar.boundingBox())!.height - 1);
    await captureApproval(page, "approval-designer-desktop", designer);
    const simulator = designer.locator(".ap-simulation");
    await simulator.locator("summary").click();
    await simulator.getByLabel("总天数").fill("5");
    await expect(simulator.locator("li")).toHaveCount(1);
    await simulator.getByLabel("总天数").fill("6");
    await expect(simulator.locator("li")).toHaveCount(2);
    await expect(simulator).toContainText("部门负责人");
    await simulator.evaluate(element => element.scrollIntoView({ block: "center" }));
    await captureApproval(page, "route-test-desktop", designer);
    await page.setViewportSize({ width: 375, height: 812 });
    await simulator.evaluate(element => element.scrollIntoView({ block: "center" }));
    await captureApproval(page, "route-test-phone", designer);
    await designer.getByRole("button", { name: "基本信息", exact: true }).click();
    await expect(designer.locator('[data-section="basics"]')).toBeFocused();
    await expect.poll(async () => (await nav.boundingBox())!.y).toBeGreaterThanOrEqual((await bar.boundingBox())!.height - 1);
    const navBox = (await nav.boundingBox())!;
    expect((await designer.locator('[data-section="basics"]').boundingBox())!.y).toBeGreaterThanOrEqual(navBox.y + navBox.height - 1);
    await expect(designer.locator(".ap-designer-actions")).toBeInViewport();
    await captureApproval(page, "approval-designer-phone", designer);
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.getByRole("button", { name: "取消", exact: true }).click();
    await page.getByRole("button", { name: "新建模板" }).click();
    await designer.getByRole("button", { name: "高级编排", exact: true }).click();
    await designer.getByRole("button", { name: "表单字段", exact: true }).click();
    await expect(designer.getByLabel("字段标识")).toHaveCount(2);
    await expect(designer.getByLabel("字段标识").first()).toHaveValue("title");
    await expect(designer.getByLabel("字段标识").last()).toHaveValue("reason");
    await expect(designer.locator(".ap-field-settings")).toHaveCount(0);
    await captureApproval(page, "approval-blank-desktop", designer);
    await page.setViewportSize({ width: 375, height: 812 });
    await designer.getByRole("button", { name: "表单字段", exact: true }).click();
    await captureApproval(page, "approval-blank-phone", designer);
    const tools = designer.locator(".ap-route-tools");
    const undo = tools.getByRole("button", { name: "撤销" });
    const redo = tools.getByRole("button", { name: "重做" });
    const enter = tools.getByRole("button", { name: "进入全屏" });
    const exit = tools.getByRole("button", { name: "退出全屏" });
    const screen = designer.locator(".ap-route-frame[data-fullscreen]");
    const expandIcon = await enter.locator("svg path").first().getAttribute("d");
    await enter.click();
    await expect(exit).toHaveAttribute("aria-pressed", "true");
    expect(await exit.locator("svg path").first().getAttribute("d")).not.toBe(expandIcon);
    expect(await screen.boundingBox()).toEqual({ x: 0, y: 0, width: 375, height: 812 });
    await captureApproval(page, "workflow-fullscreen-phone", screen);
    await expect(undo).toBeDisabled();
    await expect(redo).toBeDisabled();
    await tools.getByRole("button", { name: "添加条件分支" }).click();
    await expect(designer.getByLabel("判断字段")).toHaveValue("title");
    await expect(undo).toBeVisible();
    await undo.click();
    await expect(designer.locator(".ap-node")).toHaveCount(1);
    await redo.click();
    await expect(designer.getByLabel("判断字段")).toHaveValue("title");
    const label = designer.locator(".ap-inspect .ap-branch input").first();
    const initialBranchLabel = await label.inputValue();
    await label.selectText();
    await label.pressSequentially("ABC");
    await undo.click();
    await expect(label).toHaveValue(initialBranchLabel);
    await tools.getByRole("button", { name: "添加条件分支" }).press("Control+Shift+z");
    await expect(label).toHaveValue("ABC");
    await tools.getByRole("button", { name: "添加条件分支" }).press("Meta+z");
    await expect(label).toHaveValue(initialBranchLabel);
    await label.fill("替代分支");
    await expect(redo).toBeDisabled();
    const simulate = tools.getByRole("button", { name: "模拟执行" });
    const simulation = page.locator(".ap-author-dialog");
    // Escape immediately, before waiting for validation or the dialog's initial focus.
    await simulate.click();
    await expect(simulation).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(simulation).toBeHidden();
    await expect(exit).toBeInViewport();
    await simulate.click();
    await expect(simulation.locator(".ap-error").first()).toBeVisible();
    await expect(simulation.getByRole("button", { name: "开始模拟" })).toBeDisabled();
    await page.keyboard.press("Escape");
    await expect(simulation).toBeHidden();
    await expect(exit).toBeInViewport();
    await expect(label).toHaveValue("替代分支");
    await page.setViewportSize({ width: 1440, height: 900 });
    await expectBeside(screen.locator(".ap-map"), screen.locator(".ap-inspect"));
    await captureApproval(page, "workflow-fullscreen-desktop", screen);
    await label.press("Escape");
    await expect(enter).toBeFocused();
    await expect(screen).toHaveCount(0);
    await expect(label).toHaveValue("替代分支");
    await expect(undo).toBeEnabled();
    await enter.click();
    await exit.click();
    await expect(enter).toHaveAttribute("aria-pressed", "false");
    await page.getByRole("button", { name: "取消", exact: true }).click();
    await page.goto(`${server.origin}/#/flows/approvals/templates?starter=expense-claim`);
    await expect(page).toHaveURL(/#\/approvals\/templates\?starter=expense-claim$/);
    await expect(page.locator('input[value="报销标题"]')).toBeVisible();
    await expect(designer.locator(".ap-field-settings select")).toHaveValue("totalAmount");
    await expect(designer.locator('.ap-field-settings input[value="USD"]')).toBeVisible();
    await designer.locator(".ap-node").filter({ hasText: "直属主管审核" }).click();
    await expect(designer.locator('.ap-inspect input[value="直属主管审核"]')).toBeVisible();
    await page.goto(server.origin + "/#/approvals/templates?starter=simple-expenses");
    await expect(designer.getByRole("button", { name: "高级编排" })).toBeVisible();
    await expect(designer.locator('input[value="简易报销"]')).toBeVisible();
    const simpleFields = designer.locator("section.ap-designer-section");
    const simpleChain = designer.locator('[data-section="chain"]');
    await expectBeside(simpleFields, simpleChain);
    await captureApproval(page, "quick-zh-desktop", designer);
    await page.setViewportSize({ width: 390, height: 844 });
    expect((await simpleChain.boundingBox())!.y).toBeGreaterThan((await simpleFields.boundingBox())!.y);
    await captureApproval(page, "quick-zh-phone", designer);
    const missingZh = await page.evaluate(() =>
      (globalThis as unknown as { openWorkspaceMessages?: { missing: (locale: string) => { id: string }[] } })
        .openWorkspaceMessages?.missing("zh-CN") ?? [],
    );
    expect(missingZh.filter((m) => m.id.startsWith("approvals."))).toEqual([]);
  } finally {
    await Promise.all(extraContexts.map((c) => c.close().catch(() => undefined)));
    await server.stop();
  }
});

test("An assistant proposal stays local until the author reviews and confirms publication", async ({ page }) => {
  test.setTimeout(180_000);
  const server = await freshServer(`${CORE},files,drive,office,automation,features,models,notifications,approvals`, "embedded");
  const stub = await startModelStub();
  const call = (id: string, input: object = {}) => postCap(page, server.origin, id, input);
  try {
    await page.goto(server.link);
    await makeAdministrator(page);
    await page.getByRole("button", { name: "Skip AI setup for now", exact: true }).click();
    await skipStarterPack(page);
    await page.getByRole("button", { name: "Open the workspace" }).click();
    const { id } = await postCap<{ id: string }>(page, server.origin, "models.connection.create", {
      preset: "openai-compatible", name: "Approval test", address: stub.url, key: STUB_KEY,
    });
    await call("models.connection.test", { id });
    await call("models.default.set", { kind: "chat", model: { connection: id, model: "gpt-4.1" } });
    await turnOnWithDefaults(call, ["approvals.drafts"]);
    const edits = [
      { action: "rename", name: "Policy release" },
      { action: "insert", anchor: "step-1", node: {
        id: "joint", label: "Management review", kind: "step", mode: "all", target: { kind: "manager", level: 2 },
      } },
    ];
    await fetch(`http://127.0.0.1:${stub.port}/stub/script`, {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ model: "gpt-4.1", responses: [
        { text: JSON.stringify({
          name: "Leave", questions: [], fields: [{ id: "days", type: "number", label: "Days", required: true }],
          nodes: [{ id: "manager", label: "Manager", kind: "step", mode: "all", target: { kind: "manager", level: 1 } }],
          settings: { awayDelegate: true, showUpcomingProgress: null, remindAfterHours: null, escalateAfterHours: null },
        }) },
        { text: JSON.stringify({ questions: [], edits: [{ action: "insert", node: {
          id: "wrong", label: "Substituted reviewer", kind: "step", mode: "all", target: { kind: "users", userIds: ["someone-else"] },
        } }] }) },
        { text: JSON.stringify({ questions: ["Which level?"], edits: [] }) },
        { text: JSON.stringify({ questions: [], edits }) },
      ] }),
    });
    const created = await call("approvals.template.generate", { goal: "Create a leave workflow with required days and a manager review." });
    expect(created).toMatchObject({
      issues: [], design: {
        name: "Leave", formSchema: { fields: [{ id: "days", required: true }] },
        chainSpec: { nodes: [{ target: { kind: "manager", level: 1 } }] },
        specialCases: { awayDelegate: { enabled: true } },
      },
    });
    await page.goto(`${server.origin}/#/approvals/templates`);
    await page.getByRole("button", { name: "New template", exact: true }).click();
    const designer = page.locator(".ap-designer");
    await designer.getByRole("button", { name: "Draft with assistant" }).click();
    const dialog = page.locator(".ap-author-dialog");
    const goal = dialog.getByLabel("Describe what to add or change");
    await goal.fill("Add a review by Jordan Doe.");
    await dialog.getByText("Suggest changes").click();
    await expect(dialog.getByRole("alert")).toContainText("could not be verified");
    await expect(dialog.getByText("Apply to draft")).toHaveCount(0);
    await goal.fill("Add a management review to policy release.");
    await dialog.getByText("Suggest changes").click();
    await expect(dialog.getByText("Which level?")).toBeVisible();
    await expect(dialog.getByText("Apply to draft")).toHaveCount(0);
    await goal.fill("Name it Policy release. Ask the second-level manager after the team lead.");
    await dialog.getByText("Suggest changes").click();
    await expect(dialog.getByText("Management review")).toBeVisible();
    await dialog.getByText("Apply to draft").click();
    await expect(designer.locator(".ap-node")).toHaveCount(2);
    await designer.getByRole("button", { name: "Save and publish" }).click();
    await expect(dialog.getByText("Management review")).toBeVisible();
    const before = await postCap<{ templates: unknown[] }>(page, server.origin, "approvals.template.list", { includeAll: true });
    expect(before.templates).toHaveLength(0);
    await dialog.getByRole("button", { name: "Confirm publication" }).click();
    await expect(designer.getByText("Template version published.")).toBeVisible();
    const after = await postCap<{ templates: { name: string; activeVersion: number }[] }>(page, server.origin, "approvals.template.list");
    expect(after.templates).toMatchObject([{ name: "Policy release", activeVersion: 1 }]);
  } finally {
    await stub.close();
    await server.stop();
  }
});

test("Quick templates, formatted proposals, staged department review and approved leave cover", async ({ browser, page }) => {
  test.setTimeout(210_000);
  const server = await freshServer(`${CORE},files,drive,office,automation,notifications,approvals`, "embedded");
  const contexts: Awaited<ReturnType<typeof browser.newContext>>[] = [];
  async function member(name: string) {
    const invite = await postCap<{ link: string }>(page, server.origin, "organization.invitation.create", {
      email: name.split(" ")[0].toLowerCase() + "@example.com", role: "member", link: true,
    });
    const user = await joinMember(browser, server.origin, invite.link, name);
    contexts.push(user.ctx);
    return user;
  }
  async function both(target: Page, name: string, surface: Locator) {
    for (const [layout, size] of [["desktop", { width: 1440, height: 900 }], ["phone", { width: 390, height: 844 }]] as const) {
      await target.setViewportSize(size);
      await target.evaluate(() => document.fonts.ready);
      await captureApproval(target, name + "-" + layout, surface);
    }
    await target.setViewportSize({ width: 1440, height: 900 });
  }
  try {
    await page.goto(server.link);
    await makeAdministrator(page);
    await skipStarterPack(page);
    await page.getByRole("button", { name: "Open the workspace" }).click();
    const author = await member("Grace Hopper");
    const manager = await member("Linus Torvalds");
    const legal = await member("Mia Chen");
    const operations = await member("Sam Rivera");
    const substitute = await member("Alex Morgan");
    const director = await member("Robin Patel");
    for (const [userId, managerId] of [[author.id, manager.id], [legal.id, director.id]]) {
      await postCap(page, server.origin, "organization.member.profile.update", { userId, managerId });
    }
    const legalDept = await postCap<{ id: string }>(page, server.origin, "organization.department.create", { name: "Legal", headIds: [legal.id] });
    const opsDept = await postCap<{ id: string }>(page, server.origin, "organization.department.create", { name: "Operations", headIds: [operations.id] });
    await page.goto(server.origin + "/#/approvals/templates");
    await expect(page.locator(".ap-quick")).toHaveCount(4);
    await both(page, "quick-templates", page.locator(".ap-quick").first());
    await page.locator(".ap-quick").filter({ hasText: "General request" }).getByRole("button", { name: "Customize" }).click();
    const designer = page.locator(".ap-designer");
    await expect(designer.getByRole("button", { name: "Advanced setup" })).toBeVisible();
    await both(page, "quick-setup", designer);
    await designer.getByLabel("Who reviews this request?").selectOption("sequence");
    await expect(designer.locator(".ap-route-step")).toHaveCount(2);
    for (const [layout, width, height] of [["desktop", 1440, 900], ["phone", 390, 844]] as const) {
      await page.setViewportSize({ width, height });
      const chain = designer.locator('[data-section="chain"]');
      await chain.evaluate(node => node.scrollIntoView({ block: "center" }));
      await expect(chain.locator(".ap-route-step").last()).toBeInViewport();
      await captureApproval(page, "quick-sequence-" + layout, designer);
    }
    await page.setViewportSize({ width: 1440, height: 900 });
    await designer.getByLabel("Who reviews this request?").selectOption("manager");
    await designer.getByRole("button", { name: "Advanced setup" }).click();
    await designer.getByRole("button", { name: "Quick setup" }).click();
    await designer.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(page.locator(".ap-card").filter({ hasText: "General request" })).toHaveCount(0);
    await page.locator(".ap-quick").filter({ hasText: "Time off" }).getByRole("button", { name: "Use & publish" }).click();
    await expect(page.locator(".ap-card").filter({ hasText: "Time off" })).toBeVisible();
    const policy = await postCap<{ id: string }>(page, server.origin, "approvals.template.create", {
      name: "Policy review", category: "general", publish: true,
      formSchema: { fields: [{ id: "reason", label: "Proposal", type: "paragraph", required: true }] },
      chainSpec: { showUpcomingProgress: true, nodes: [
        { id: "manager", kind: "step", mode: "any_one", label: "Team lead", target: { kind: "manager" } },
        { id: "joint", kind: "step", mode: "all", label: "Legal and Operations", target: {
          kind: "department_heads", departmentIds: [legalDept.id, opsDept.id],
        } },
        { id: "director", kind: "step", mode: "any_one", label: "Final sign-off", target: { kind: "users", userIds: [director.id] } },
      ] },
    });
    await page.reload();
    await page.locator(".ap-card").filter({ hasText: "Policy review" }).getByRole("button", { name: "Edit", exact: true }).click();
    await designer.getByRole("button", { name: "Approval chain", exact: true }).click();
    await designer.locator(".ap-node").filter({ hasText: "Legal and Operations" }).click();
    await designer.locator(".ap-inspect .ow-dept-trigger").click();
    const departments = page.locator(".ow-dept-dialog");
    await expect(departments.getByRole("checkbox", { checked: true })).toHaveCount(2);
    for (const layout of ["desktop", "phone"]) {
      if (layout === "phone") await page.setViewportSize({ width: 390, height: 844 });
      await departments.evaluate(element => element.scrollIntoView({ block: "center" }));
      await captureApproval(page, "department-setup-" + layout, departments);
    }
    await page.setViewportSize({ width: 1440, height: 900 });
    await departments.getByRole("searchbox").fill("Legal");
    await expect(departments.getByRole("checkbox")).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(departments).toBeHidden();
    const versions = designer.getByRole("button", { name: "Versions", exact: true });
    await versions.click();
    const comparison = designer.locator('[data-section="versions"]');
    await expect(comparison).toContainText("No changes");
    await designer.getByLabel("Template name", { exact: true }).fill("Updated policy review");
    await versions.click();
    await expect(comparison.getByRole("listitem")).toHaveText("Template name");
    for (const [layout, width, height] of [["desktop", 1440, 900], ["phone", 390, 844]] as const) {
      await page.setViewportSize({ width, height });
      await versions.click();
      await expect(comparison).toBeInViewport();
      await captureApproval(page, "version-compare-" + layout, comparison);
    }
    await page.setViewportSize({ width: 1440, height: 900 });
    await designer.getByLabel("Template name", { exact: true }).fill("Policy review");
    await designer.getByRole("button", { name: "Cancel", exact: true }).click();
    await page.locator(".ap-card").filter({ hasText: "Policy review" }).getByRole("button", { name: "Duplicate" }).click();
    await expect(designer.getByLabel("Template name", { exact: true })).toHaveValue("Copy of Policy review");
    await expect(versions).toHaveCount(0);
    const copiedNodes = designer.locator(".ap-node");
    await expect(copiedNodes).toHaveCount(3);
    await copiedNodes.last().click();
    await expect(designer.locator('.ap-inspect input[value="Final sign-off"]')).toBeVisible();
    await designer.getByRole("button", { name: "Cancel", exact: true }).click();
    await author.page.goto(server.origin + "/#/approvals");
    await author.page.getByRole("button", { name: "New request" }).first().click();
    const form = author.page.getByRole("dialog", { name: "New approval request" });
    await form.getByRole("button", { name: "Add Policy review to favorites" }).click();
    await both(author.page, "template-picker", form);
    await form.locator(".ap-choice").filter({ hasText: "Policy review" }).click();
    await form.getByLabel("Request title").fill("Customer support coverage");
    const editor = form.getByRole("textbox", { name: "Proposal" });
    await editor.fill("Weekend coverage");
    await form.getByLabel("Approval template").selectOption({ label: "Time off" });
    await expect(form.getByLabel("Request title")).toHaveValue("");
    await form.getByRole("button", { name: "Browse templates" }).click();
    await expect(form).toContainText("Continue a draft");
    await form.locator(".ap-choice").filter({ hasText: "Policy review" }).click();
    await expect(editor).toContainText("Weekend coverage");
    await expect(form.getByLabel("Request title")).toHaveValue("Customer support coverage");
    await both(author.page, "draft-restored", form);
    await editor.click();
    await editor.press("ControlOrMeta+A");
    await form.getByRole("button", { name: "Bold", exact: true }).click();
    await editor.press("ArrowRight");
    await editor.press("End");
    await editor.press("Enter");
    await editor.press("ControlOrMeta+b");
    await author.page.keyboard.insertText("Run a four-week pilot with the service team. Track response times and review customer feedback before expanding coverage.");
    await editor.press("Enter");
    await form.getByRole("button", { name: "Bulleted list" }).click();
    await author.page.keyboard.insertText("Operations will publish the weekend rota.");
    await editor.press("Enter");
    await author.page.keyboard.insertText("Legal will review the updated terms.");
    await expect(form.locator("aside")).toContainText("Legal and Operations");
    await both(author.page, "memo", form);
    await form.getByRole("button", { name: "Expand editor" }).click();
    const full = author.page.locator(".ow-prose-dialog");
    await expect(full.locator("strong").first()).toContainText("Weekend coverage");
    await expect(full.locator("li")).toHaveCount(2);
    await both(author.page, "expanded-writing", full);
    await full.getByRole("button", { name: "Return to form" }).click();
    await form.getByRole("button", { name: "Submit request" }).click();
    await expect(form).toBeHidden();
    const { items } = await postCap<{ items: { id: string }[] }>(author.page, server.origin, "approvals.hub.list", { view: "sent", templateId: policy.id });
    const id = items[0].id;
    await legal.page.goto(server.origin + "/#/approvals");
    await legal.page.getByRole("button", { name: "All approvals" }).click();
    await expect(legal.page.getByText("Stage 1 of 3")).toBeVisible();
    await expect(legal.page.getByText("Customer support coverage")).toHaveCount(0);
    await both(legal.page, "upcoming", legal.page.locator(".ap-progress").first());
    await legal.page.getByRole("button", { name: "New request" }).first().click();
    const leave = legal.page.getByRole("dialog", { name: "New approval request" });
    await leave.locator(".ap-choice").filter({ hasText: "Time off" }).click();
    const today = new Date().toISOString().slice(0, 10);
    const end = new Date(Date.now() + 7 * 86400000).toISOString().slice(0, 10);
    await leave.getByLabel("Start date").fill(today);
    await leave.getByLabel("End date").fill(end);
    await leave.getByLabel("Handover notes").fill("Alex will coordinate reviews with the team.");
    await leave.getByLabel("Delegate approvals during leave").check();
    await leave.locator(".ap-cover input[role=combobox]").fill("Alex");
    await leave.getByRole("option", { name: /Alex Morgan/ }).click();
    await leave.getByLabel("Include my pending approvals").check();
    await expect(leave.locator("aside")).toContainText("Robin Patel");
    await both(legal.page, "leave-cover", leave);
    await leave.getByRole("button", { name: "Submit request" }).click();
    await expect(leave).toBeHidden();
    const leaveRequest = (await postCap<{ items: { id: string }[] }>(legal.page, server.origin, "approvals.hub.list", { view: "sent" })).items[0];
    const cover = () => postCap<{ delegate: { delegateUserId: string } | null }>(legal.page, server.origin, "approvals.delegate.get");
    expect((await cover()).delegate).toBeNull();
    await postCap(director.page, server.origin, "approvals.request.decide", { id: leaveRequest.id, decision: "approved" });
    expect((await cover()).delegate?.delegateUserId).toBe(substitute.id);
    await legal.page.getByRole("button", { name: "Delegations", exact: true }).click();
    const delegation = legal.page.getByRole("dialog");
    await expect(delegation.getByRole("link", { name: "View approved leave" })).toBeVisible();
    await expect(delegation.getByLabel("Include my pending approvals")).toBeChecked();
    await delegation.getByLabel("Limit to selected templates").check();
    await delegation.getByLabel("Policy review").check();
    await both(legal.page, "manage-cover", delegation);
    await postCap(manager.page, server.origin, "approvals.request.decide", { id, decision: "approved" });
    await postCap(operations.page, server.origin, "approvals.request.decide", { id, decision: "approved" });
    await substitute.page.goto(server.origin + "/#/approvals/" + id);
    const pane = substitute.page.locator(".ap-reading-pane");
    await expect(pane.locator(".ap-step-active")).toContainText("1 of 2 approved");
    await expect(pane.locator("progress")).toHaveAttribute("value", "1.5");
    await expect(pane.locator(".ow-prose li")).toHaveCount(2);
    await expect(pane.locator(".ow-prose strong").first()).toContainText("Weekend coverage");
    await both(substitute.page, "joint-review", pane);
    await substitute.page.setViewportSize({ width: 390, height: 844 });
    await pane.getByRole("button", { name: "Approval chain" }).click();
    await pane.locator(".ap-step-active").evaluate(element => element.scrollIntoView({ block: "center" }));
    await captureApproval(substitute.page, "joint-progress-phone", pane.locator(".ap-step-active"));
    const next = await postCap<{ steps: { status: string; decisions: { onBehalfOfUserId?: string }[] }[] }>(
      substitute.page, server.origin, "approvals.request.decide", { id, decision: "approved" },
    );
    expect(next.steps[1].decisions.some(d => d.onBehalfOfUserId === legal.id)).toBe(true);
    expect(next.steps[2].status).toBe("active");
    await postCap(director.page, server.origin, "approvals.request.decide", { id, decision: "approved" });
    await author.page.goto(server.origin + "/#/approvals/" + id);
    await author.page.bringToFront();
    await expect(author.page.locator(".ap-pill-status-approved").first()).toBeVisible({ timeout: 22000 });
    await both(author.page, "complete", author.page.locator(".ap-reading-pane"));

    // Exercise a memo that exceeds both viewports and edit its final paragraph in expanded mode.
    await author.page.getByRole("button", { name: "New request" }).first().click();
    await form.locator(".ap-choice").filter({ hasText: "Policy review" }).click();
    await expect(form.getByLabel("Request title")).toHaveValue("");
    await form.getByLabel("Request title").fill("Weekend coverage implementation plan");
    const notes = [
      "Pilot scope and responsibilities",
      "The service desk will extend weekend support for four weeks. The trial covers urgent cases from existing customers. All other inquiries stay in the weekday queue.",
      "Schedule and handover",
      "A duty lead owns the queue from 09:00 to 17:00. Before the shift starts, the weekday lead shares the open escalations and confirms the on-call contact.",
      "Customer communication",
      "Publish the updated hours in the help center and include the local time zone. For cases that need specialist review, agree on a follow-up time with the customer.",
      "Review criteria",
      "Review response times, unresolved cases, and overtime each Monday. Revisit staffing if the queue grows for two weekends in a row.",
      ...Array.from({ length: 30 }, (_, i) => "Service region " + (i + 1) + " — Confirm coverage with the local team and record exceptions in the shared handover log."),
    ].join("\n");
    await editor.fill(notes);
    await form.getByRole("button", { name: "Expand editor" }).click();
    const writing = full.getByRole("textbox", { name: "Proposal" });
    await expect(writing).toContainText("Service region 30");
    await writing.press("ControlOrMeta+A");
    await writing.press("ArrowRight");
    await author.page.keyboard.insertText(" Final review on Monday.");
    await expect(writing).toContainText("handover log. Final review on Monday.");
    await writing.evaluate(element => { element.scrollTop = 0; });
    await both(author.page, "long-writing", full);
    expect(await writing.evaluate(element => element.scrollHeight > element.clientHeight)).toBe(true);
    await full.getByRole("button", { name: "Return to form" }).click();
    await expect(editor).toContainText("Final review on Monday.");
    await form.getByRole("button", { name: "Submit request" }).click();
    await expect(form).toBeHidden();
    await expect(author.page.locator(".ap-reading-pane .ow-prose")).toContainText("Final review on Monday.");
    await both(author.page, "long-reading", author.page.locator(".ap-reading-pane"));
    await postCap(author.page, server.origin, "approvals.request.create", {
      templateId: policy.id, title: "Service coverage handover", formValues: { reason: "Approve the handover plan." },
    });
    await manager.page.goto(server.origin + "/#/approvals");
    await manager.page.getByText("Summary for this list").click();
    await both(manager.page, "inbox-summary", manager.page.locator(".ap-bulk"));
    await manager.page.getByRole("button", { name: "Select requests" }).click();
    await manager.page.getByRole("checkbox", { name: "Service coverage handover" }).check();
    await manager.page.getByRole("checkbox", { name: "Weekend coverage implementation plan" }).check();
    await manager.page.getByRole("button", { name: "Approve selected (2)" }).click();
    const confirm = manager.page.locator(".ow-confirm-action");
    await both(manager.page, "multi-approve", confirm);
    await confirm.getByRole("button", { name: "Confirm approval" }).click();
    await expect(manager.page.getByText("Approved 2 requests.")).toBeVisible();
  } finally {
    for (const context of contexts) await context.close();
    await server.stop();
  }
});

test("Review layouts fit submitted material before revealing it and preserve native controls", async ({ browser, page }) => {
  test.setTimeout(180_000);
  const server = await freshServer(`${CORE},files,drive,office,exchange,automation,notifications,approvals`, "embedded");
  const { origin } = server;
  let member: Awaited<ReturnType<typeof joinMember>> | undefined;
  try {
    await page.goto(server.link);
    await makeAdministrator(page);
    await skipStarterPack(page);
    await page.getByRole("button", { name: "Open the workspace" }).click();
    const invite = await postCap<{ link: string }>(page, origin, "organization.invitation.create", {
      email: "editor@example.com", role: "member", link: true,
    });
    member = await joinMember(browser, origin, invite.link, "Jordan Lee");
    const reviewer = member.page;
    const create = (input: object) => postCap<{ id: string }>(page, origin, "office.document.create", input);
    const brief = await create({
      kind: "doc", name: "Launch brief",
      text: [
        "# Launch brief", "Decision requested", "Approve the limited release of the partner portal to the pilot group on Monday.",
        "# What changes", "Customers will be able to track project milestones, review signed proposals and contact the delivery team in one place.",
        "# Readiness", "Support and Operations have reviewed the handover plan. They will meet at the end of the first two days to resolve open issues.",
        ...Array.from({ length: 42 }, (_, i) => `Checkpoint ${i + 1}   Review feedback with the regional owners and document the next steps before expanding the pilot.`),
      ].join("\n"),
    });
    const slides = await create({ kind: "slide", name: "Release plan", slides: [
      { title: "Partner portal", body: "Pilot launch   /   Monday\nOperations and Support" },
      { title: "Decision points", body: "Confirm the pilot group\nReview customer feedback\nSign off on the rollout" },
    ] });
    const board = await create({ kind: "board", name: "Service map" });
    await postCap(page, origin, "office.board.add", { id: board.id, items: [
      { type: "sticky", key: "pilot", color: "blue", text: "Pilot group", left: 1600, top: 1200 },
      { type: "sticky", key: "feedback", color: "orange", text: "Collect feedback", left: 1880, top: 1200 },
      { type: "sticky", key: "release", color: "green", text: "Roll out", left: 2160, top: 1200 },
      { type: "connector", from: "pilot", to: "feedback" }, { type: "connector", from: "feedback", to: "release" },
    ] });
    const table = await create({ kind: "base", name: "Pilot participants" });
    await postCap(page, origin, "office.base.write", { id: table.id, records: [{ values: { Name: "North division" } }, { values: { Name: "West division" } }] });
    const bytes = makeMinimalPdf(["Partner portal   /   Pilot acceptance checklist", "Sign-off and delivery"]);
    const upload = await page.request.post(origin + "/workspace-api/files", {
      headers: { origin }, data: { kind: "upload", name: "Acceptance.pdf", mediaType: "application/pdf", size: bytes.length, parentId: null },
    });
    expect(upload.status(), await upload.text()).toBe(201);
    const pdf = await upload.json();
    const put = async (data: Buffer) => {
      const saved = await page.request.put(origin + routes.fileBytes(pdf.id), { headers: { origin, "content-type": "application/octet-stream" }, data });
      expect(saved.ok(), await saved.text()).toBe(true);
    };
    await put(bytes);
    const files = [brief, slides, board, table, pdf];
    for (const { id } of files) {
      await postCap(page, origin, "drive.access.grant", { id, subject: { kind: "user", id: member.id }, role: "viewer" });
    }
    const template = await postCap<{ id: string }>(page, origin, "approvals.template.create", {
      slug: "launch", name: "Launch review", category: "project", publish: true,
      formSchema: { fields: [{ id: "scope", label: "Scope", type: "short_text", required: true }] },
      chainSpec: { nodes: [{ id: "lead", kind: "step", mode: "any_one", label: "Project lead", target: { kind: "users", userIds: [member.id] } }] },
    });
    const request = await postCap<{ id: string }>(page, origin, "approvals.request.create", {
      templateId: template.id, title: "Partner portal pilot", formValues: { scope: "Pilot group" },
      attachments: files.map(({ id }) => ({ fileId: id })),
    });
    await put(makeMinimalPdf(["This replacement must not appear in the submitted version."]));
    await reviewer.setViewportSize({ width: 1440, height: 900 });
    await reviewer.goto(origin + "/#/approvals/" + request.id);
    // Sample every frame so that a passing final screenshot cannot hide an exposed, unfitted canvas.
    const renderingErrors: string[] = [];
    reviewer.on("pageerror", error => renderingErrors.push(error.message));
    const flash = await reviewer.evaluateHandle(() => {
      const issues = new Set<string>();
      function sample() {
        const host = document.querySelector<HTMLElement>(".dr-review-expanded .dv-office-host");
        if (host && host.clientWidth > 0 && getComputedStyle(host).visibility === "visible" && Number(getComputedStyle(host).opacity) > 0) {
          if (host.dataset.state === "loading") issues.add("Visible before fit");
          if (host.querySelector('[data-u-comp="workbench-skeleton-toolbar"]')) issues.add("Visible placeholder");
        }
        requestAnimationFrame(sample);
      }
      sample();
      return issues;
    });
    await reviewer.getByRole("button", { name: "Launch brief", exact: true }).click();
    const viewer = reviewer.locator(".dr-review-expanded");
    const tabs = viewer.locator(".dr-review-files");
    const host = viewer.locator(".dv-office-host");
    const select = async (name: string) => {
      await tabs.getByRole("button", { name }).click();
      await expectReview(viewer);
      await expect(host).toHaveCSS("visibility", "visible");
    };
    for (const [layout, width, height] of [["desktop", 1440, 900], ["phone", 390, 844]] as const) {
      await reviewer.setViewportSize({ width, height });
      await select("Launch brief");
      await captureApproval(reviewer, "fit-doc-" + layout, viewer);
      const documentPage = host.locator("canvas:visible").first();
      const start = await documentPage.screenshot();
      await documentPage.hover();
      await reviewer.mouse.wheel(0, 980);
      await expect.poll(async () => (await documentPage.screenshot()).equals(start)).toBe(false);
      await captureApproval(reviewer, "scroll-doc-" + layout, viewer);
      await select("Release plan");
      const next = viewer.getByRole("button", { name: "Next slide" });
      await expect(next).toBeEnabled();
      await expect(host.locator("[data-slide-ruler-axis]")).toHaveCount(0);
      await expect(host.locator("[data-slide-canvas-host] canvas").first()).toBeVisible();
      await next.click();
      await expect(viewer.getByText("Slide 2 of 2")).toBeVisible();
      await expect(next).toBeDisabled();
      await captureApproval(reviewer, "fit-slides-" + layout, viewer);
      if (layout === "phone") {
        await reviewer.setViewportSize({ width: height, height: width });
        await host.press("ArrowLeft");
        await expect(viewer.getByText("Slide 1 of 2")).toBeVisible();
        await captureApproval(reviewer, "fit-slides-landscape", viewer);
        await reviewer.setViewportSize({ width, height });
      }
      await select("Service map");
      await viewer.getByRole("button", { name: "Fit to content" }).click();
      await captureApproval(reviewer, "fit-board-" + layout, viewer);
      await select("Pilot participants");
      await expect(viewer.locator(".dr-review-navigation")).toHaveCount(0);
      await captureApproval(reviewer, "fit-base-" + layout, viewer);
      const original = reviewer.waitForResponse(response => {
        const url = new URL(response.url());
        return url.pathname === routes.fileContent(pdf.id) && url.searchParams.get("docVersion") === "1";
      });
      await select("Acceptance.pdf");
      expect(await (await original).body()).toEqual(bytes);
      const pages = host.locator("[data-pdf-scroll-container]");
      await expect(pages).toBeVisible();
      await expect.poll(() => pages.evaluate(node => node.scrollWidth - node.clientWidth)).toBeLessThanOrEqual(1);
      await captureApproval(reviewer, "fit-pdf-" + layout, viewer);
      await pages.evaluate(node => { node.scrollTop = node.scrollHeight; });
      await expect.poll(() => pages.evaluate(node => node.scrollTop)).toBeGreaterThan(0);
    }
    expect(await flash.evaluate(issues => Array.from(issues))).toEqual([]);
    expect(renderingErrors).toEqual([]);

    // The generic upload route opens today's bytes. History must use the pinned viewer instead.
    await page.goto(origin + "/#/files");
    await page.getByRole("button", { name: "Actions for Acceptance.pdf" }).click();
    await page.getByRole("menuitem", { name: "Version history & approvals" }).click();
    const history = page.locator(".dr-versions-section");
    await history.locator("summary").click();
    const requested = page.waitForResponse(response => {
      const url = new URL(response.url());
      return url.pathname === routes.fileContent(pdf.id) && url.searchParams.get("docVersion") === "1";
    });
    await history.getByTestId("drive-version-open-1").click();
    expect(await (await requested).body()).toEqual(bytes);
    const pinned = page.locator(".dr-review-expanded");
    await expectReview(pinned, 1);
    await captureApproval(page, "drive-upload-history", pinned);
  } finally {
    await member?.ctx.close();
    await server.stop();
  }
});

test("Business categories across Admin, the Approval Center, reports and Drive", async ({ browser, page }) => {
  test.setTimeout(180_000);
  const server = await freshServer(`${CORE},files,drive,office,exchange,automation,notifications,approvals`, "embedded");
  const { origin } = server;
  let reviewer: Awaited<ReturnType<typeof joinMember>> | undefined;
  const go = (path: string) => page.goto(origin + "/#/" + path);
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const dialog = page.getByRole("dialog");
  const panel = page.locator(".ap-panel");
  async function both(name: string, surface: Locator, focus?: Locator) {
    for (const [layout, width, height] of [["desktop", 1440, 900], ["phone", 390, 844]] as const) {
      await page.setViewportSize({ width, height });
      if (focus) await focus.evaluate(el => el.scrollIntoView({ block: "center" }));
      await page.evaluate(async () => {
        await document.fonts.ready;
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      });
      await captureApproval(page, name + "-" + layout, surface);
    }
    await page.setViewportSize({ width: 1440, height: 900 });
  }
  try {
    await page.goto(server.link);
    await makeAdministrator(page);
    await skipStarterPack(page);
    await button("Open the workspace").click();
    const invite = await postCap<{ link: string }>(page, origin, "organization.invitation.create", {
      email: "lee@example.com", role: "member", link: true,
    });
    reviewer = await joinMember(browser, origin, invite.link, "Jordan Lee");
    await reviewer.page.goto(origin + "/#/approvals");
    await expect(reviewer.page.getByRole("heading", { name: "Awaiting me" })).toBeVisible();
    await expect(reviewer.page.locator(".ap-nav")).not.toContainText("Business categories");
    await expect(reviewer.page.locator(".ap-nav")).not.toContainText("Analytics");
    const memberPanel = reviewer.page.locator(".ap-panel");
    await reviewer.page.goto(origin + "/#/approvals/categories");
    await expect(memberPanel.getByRole("alert")).toContainText("organization-wide category access");
    await expect(memberPanel.locator(".ap-category")).toHaveCount(0);
    await reviewer.page.goto(origin + "/#/approvals/analytics");
    await expect(memberPanel.getByRole("alert")).toContainText("permission to view this report");
    await expect(memberPanel.locator(".ap-metrics")).toHaveCount(0);
    await reviewer.page.goto(origin + "/#/approvals");
    const prefs = await postCap<{ preferences: { uiLocale: { version: number } } }>(page, origin, "localization.preferences.get");
    await postCap(page, origin, "localization.preferences.update", {
      changes: { uiLocale: { value: "zh-CN", expectedVersion: prefs.preferences.uiLocale.version } },
    });
    const team = await postCap<{ id: string }>(page, origin, "organization.department.create", { name: "客户成功部" });
    const account = await page.request.get(origin + "/workspace-api/session").then(r => r.json());
    await postCap(page, origin, "organization.member.departments.set", { userId: account.principal.user.id, primaryDepartmentId: team.id });
    await go("admin/p/approvals.management");
    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("lang", "zh-CN");
    await expect(page.locator(".ap-category")).toHaveCount(10);
    await both("admin", page.locator(".ap-admin"));
    await button("新建分类").click();
    await dialog.getByLabel("分类名称").fill("财务");
    await dialog.getByRole("button", { name: "保存", exact: true }).click();
    await expect(dialog.getByRole("alert")).toContainText("不重复");
    await both("duplicate", dialog);
    await dialog.getByLabel("分类名称").fill("客户交付");
    await dialog.getByRole("button", { name: "项目", exact: true }).click();
    await dialog.getByRole("button", { name: "保存", exact: true }).click();
    await expect(dialog).toBeHidden();
    await go("approvals/categories");
    await expect(panel.getByText("客户交付", { exact: true })).toBeVisible();
    await button("上移客户交付").click();
    await expect(page.locator(".ap-category").nth(9)).toContainText("客户交付");
    await button("编辑客户交付").click();
    await dialog.getByLabel("分类名称").fill("客户服务");
    await both("edit-category", dialog);
    await dialog.getByRole("button", { name: "保存", exact: true }).click();
    await expect(panel.getByText("客户服务", { exact: true })).toBeVisible();
    const catalog = await postCap<{ categories: { id: string; name: string }[] }>(page, origin, "approvals.category.list");
    const service = catalog.categories.find(c => c.name === "客户服务")!.id;
    const titles = [
      ["project", "项目立项", "客户自助服务平台一期", "华东区试点方案"],
      ["finance", "费用申请", "季度渠道推广预算", "办公设备更新"],
      ["hr", "人事申请", "产品设计师招聘计划"],
      ["legal", "合同审查", "年度服务框架协议"],
      [service, "交付验收", "首批客户交付确认", "服务支持排班", "客户培训安排"],
    ];
    for (const [category, name, ...subjects] of titles) {
      const template = await postCap<{ id: string }>(page, origin, "approvals.template.create", {
        name, category, publish: true,
        formSchema: { fields: [{ id: "scope", label: "事项说明", type: "short_text", required: true }] },
        chainSpec: { nodes: [{ id: "review", kind: "step", mode: "any_one", label: "负责人审核", target: { kind: "users", userIds: [reviewer.id] } }] },
      });
      for (const [i, title] of subjects.entries()) {
        const result = await postCap<{ id: string }>(page, origin, "approvals.request.create", {
          templateId: template.id, title, formValues: { scope: title + "，请确认执行范围及时间安排。" },
        });
        if (i === 1) await postCap(reviewer.page, origin, "approvals.request.decide", { id: result.id, decision: "approved" });
        if (i === 2) await postCap(reviewer.page, origin, "approvals.request.return", { id: result.id, comment: "请补充培训日程。" });
      }
    }
    await go("approvals/templates");
    await button("新建模板").click();
    await page.getByLabel("模板名称", { exact: true }).fill("服务变更申请");
    await page.getByRole("combobox", { name: "业务分类", exact: true }).selectOption(service);
    await expect(page.locator(".ap-designer")).toContainText("草稿已保存在此标签页");
    await both("template-category", page.locator(".ap-designer"));
    await button("取消").click();

    const { id } = await postCap<{ id: string }>(page, origin, "office.document.create", {
      kind: "doc", name: "客户服务交接计划", text: "# 客户服务交接计划\n交接范围\n客户支持、现场培训与验收记录。\n\n第一阶段 · 资料核对\n确认项目联系人与服务时间，补齐验收材料。\n\n第二阶段 · 服务交接\n安排两场客户培训，并在交接后跟踪首周反馈。",
    });
    await postCap(page, origin, "drive.access.grant", { id, subject: { kind: "user", id: reviewer.id }, role: "viewer" });
    await go("files");
    await button("客户服务交接计划 的操作").click();
    await page.getByRole("menuitem", { name: "发起审批" }).click();
    await dialog.getByLabel("选择人员").fill("Jordan");
    await dialog.getByRole("option", { name: /Jordan Lee/ }).click();
    await dialog.getByLabel("业务分类").selectOption(service);
    await dialog.getByLabel("审批说明").fill("请确认交接范围及培训安排。");
    await both("drive-category", dialog, dialog.getByLabel("业务分类"));
    await dialog.getByRole("button", { name: "发起审批", exact: true }).click();
    await expect(dialog).toBeHidden();
    await go("approvals/categories");
    await expect(panel.getByText("客户服务", { exact: true })).toBeVisible();
    await both("categories", panel);
    await button("编辑客户服务").click();
    await dialog.getByRole("button", { name: "合并分类" }).click();
    await dialog.getByLabel("目标分类").selectOption("project");
    await both("merge-category", dialog);
    await dialog.getByRole("button", { name: "合并分类" }).click();
    await expect(dialog).toBeHidden();
    await expect(panel.getByText("已合并至项目")).toBeVisible();
    await button("统计分析").click();
    await expect(panel.locator(".ap-metrics strong").first()).toHaveText("10");
    await both("analytics", panel);
    for (const [label, key] of [["部门分布", "departments"], ["模板使用", "usage"], ["耗时节点", "stages"], ["每日趋势", "trend"], ["业务分类", "categories"]]) {
      await panel.getByRole("button", { name: label, exact: true }).click();
      await expect(panel.locator(".ap-measure").first()).toBeVisible();
      if (key === "stages") {
        for (const [, name] of titles) await expect(panel.getByText(name + " · 负责人审核", { exact: true })).toBeVisible();
      }
      if (key !== "categories") await both("report-" + key, panel, panel.locator(".ap-breakdown"));
    }
    await panel.getByRole("button", { name: "筛选", exact: true }).click();
    await panel.getByLabel("分类口径").selectOption("original");
    await expect(panel.locator(".ap-measure").getByRole("button", { name: "客户服务" })).toBeVisible();
    await both("report-filters", panel, panel.locator(".ap-filters"));
    await both("original", panel, panel.locator(".ap-breakdown"));
    await panel.getByRole("button", { name: "保存报表" }).click();
    await dialog.getByLabel("报表名称").fill("各类申请办理情况");
    await dialog.getByLabel("接收统计摘要").selectOption("weekly");
    await both("subscribe", dialog);
    await dialog.getByRole("button", { name: "保存", exact: true }).click();
    await expect(dialog).toBeHidden();
    await expect(panel.getByLabel("已保存的报表")).toContainText("各类申请办理情况");
    const download = page.waitForEvent("download");
    await button("导出 CSV").click();
    const csv = await readFile(await (await download).path(), "utf8");
    expect(csv).toContain("客户服务");
    expect(csv).toContain("交付验收 · 负责人审核");
    expect(csv).not.toContain("首批客户交付确认");
    await panel.locator(".ap-measure").getByRole("button", { name: "客户服务" }).click();
    await expect(panel.locator(".ap-list article")).toHaveCount(4);
    await both("filtered", panel);
    await panel.locator(".ap-card-title").filter({ hasText: "客户服务交接计划" }).click();
    await expect(dialog).toContainText("业务分类 · 客户服务");
    await expectReview(dialog);
    await both("drive-detail", dialog);
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await panel.locator(".ap-card-title").filter({ hasText: "首批客户交付确认" }).click();
    await expect(panel).toContainText("业务分类 · 客户服务");
    await both("request-detail", panel);
  } finally {
    await reviewer?.ctx.close();
    await server.stop();
  }
});

test("What waits for a person says when there is more than a page, and goes on to the oldest", async ({ browser, page }) => {
  test.setTimeout(120_000);
  const server = await freshServer(`${CORE},files,drive,office,exchange,automation,notifications,approvals`, "embedded");
  const { origin } = server;
  let requester: Awaited<ReturnType<typeof joinMember>> | undefined;
  try {
    await page.goto(server.link);
    await makeAdministrator(page);
    await skipStarterPack(page);
    await page.getByRole("button", { name: "Open the workspace", exact: true }).click();
    const { principal: { user: ada } } = await page.request.get(origin + "/workspace-api/session").then(r => r.json());
    const invite = await postCap<{ link: string }>(page, origin, "organization.invitation.create", { email: "grace@example.com", role: "member", link: true });
    requester = await joinMember(browser, origin, invite.link, "Grace Hopper");
    const template = await postCap<{ id: string }>(page, origin, "approvals.template.create", {
      name: "Purchase", category: "finance", publish: true,
      formSchema: { fields: [{ id: "what", label: "What", type: "short_text" }] },
      chainSpec: { nodes: [{ id: "review", kind: "step", label: "Review", mode: "any_one", target: { kind: "users", userIds: [ada.id] } }] },
    });
    // One more than a page holds. The first is the one a reader reaches last.
    for (let i = 0; i <= 100; i++) await postCap(requester.page, origin, "approvals.request.create", { templateId: template.id, title: `Chair ${i}`, formValues: { what: "Chair" } });

    await page.goto(origin + "/#/approvals");
    const badge = page.locator(".ap-nav .ap-badge-count");
    await expect(badge).toHaveText("100+");
    await captureApproval(page, "more-than-a-page", page.locator(".ap-nav"));
    await expect(page.getByText("Chair 100", { exact: true })).toBeVisible();
    await expect(page.getByText("Chair 0", { exact: true })).toHaveCount(0);
    await page.getByRole("button", { name: "Next", exact: true }).click();
    await expect(page.getByText("Chair 0", { exact: true })).toBeVisible();
    // The second page has one, and the badge still counts all.
    await expect(badge).toHaveText("100+");
  } finally {
    await requester?.ctx.close();
    await server.stop();
  }
});
