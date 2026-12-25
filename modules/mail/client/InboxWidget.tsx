import type { WidgetProps } from "@open-workspace/client-core/apps";
import { useWidgetAction, useWidgetData, useWidgetReport, WidgetWaiting } from "@open-workspace/client-core/desk";
import { useLocale, useT } from "@open-workspace/client-core/i18n";
import { displayNumber } from "@open-workspace/client-core/localization";
import { formatWhen } from "@open-workspace/client-core/model";
import { PersonChip } from "@open-workspace/client-core/people/PersonCard";
import { composing, UserText } from "@open-workspace/client-core/text";
import { Button } from "@open-workspace/client-core/ui/Button";
import { Archive, MailOpen, Reply } from "@open-workspace/client-core/ui/icons";
import { Figure, Widget, WidgetEmpty } from "@open-workspace/client-core/widget-kit";
import type { HeldSend, Mailbox, MailMessage, MailSummary } from "@open-workspace/mail-contracts";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { mailApi } from "./api";
import { rowActions } from "./ListActions";
import "./inbox-widget.css";

const EVENTS = ["mail.*"];
/** More mailboxes than this would cost the desk more questions than their letters are worth. */
const MAILBOXES = 2;

/** A mail as the widget shows it. */
interface Letter {
  id: string;
  /** What its sender's server named it. */
  sent?: string;
  /** Two mailboxes may name a mail alike. */
  key: string;
  /** Left out in the gallery, where nothing can be done with it. */
  box?: Mailbox;
  from: string;
  picture?: string;
  person?: string;
  subject: string;
  preview: string;
  at: number;
  unread: boolean;
  mine: boolean;
}
interface Post { letters: { box: Mailbox; mail: MailSummary }[]; unread: number }

const can = (box: Mailbox, ability: string) => !!box.abilities?.some(entry => entry.ability === ability && entry.available);
const keyOf = (box: Mailbox, mail: MailSummary) => box.address + " " + mail.id;
const address = ({ id, box }: Letter) => `#/mail/${encodeURIComponent(box?.address ?? "")}/inbox/${encodeURIComponent(id)}`;

async function inbox(): Promise<Post> {
  const boxes = (await mailApi.mailboxes()).filter(({ rights, state }) => rights.read && state !== "reconnect").slice(0, MAILBOXES);
  const read = await Promise.allSettled(boxes.map(async box => {
    const [page, places] = await Promise.all([
      mailApi.search(box.address, { folder: "inbox" }, 0, 12), can(box, "counts") ? mailApi.folders(box.address).catch(() => undefined) : undefined,
    ]);
    return {
      letters: page.messages.map(mail => ({ box, mail })),
      unread: places?.folders.find(({ folder }) => folder === "inbox")?.unread ?? page.messages.filter(({ unread }) => unread).length,
    };
  }));
  const came = read.filter(answer => answer.status === "fulfilled").map(({ value }) => value);
  // One mailbox that does not answer must not hide the other.
  if (boxes.length && !came.length) throw (read[0] as PromiseRejectedResult).reason;
  return { letters: came.flatMap(({ letters }) => letters), unread: came.reduce((sum, { unread }) => sum + unread, 0) };
}

/** What was written in this mail, without the conversation quoted under it. */
function said(text: string) {
  const lines = text.replace(/\r\n?/g, "\n").trimEnd().split("\n");
  let end = lines.length;
  while (end && /^\s*(>.*)?$/.test(lines[end - 1])) end--;
  if (end < lines.length && lines.slice(end).some(line => line.trimStart().startsWith(">")) && /[:\uff1a]\s*$/.test(lines[end - 1] ?? "")) end--;
  return lines.slice(0, end).join("\n").trim() || text.trim();
}

/** A line to answer with. A mail goes out for good, so its button says what it does, and Enter only breaks the line. */
function Answer({ to, start = "", focus, busy, send, cancel, more }: {
  to: string; start?: string; focus?: boolean; busy: boolean; send(text: string): void; cancel?(): void; more?: ReactNode;
}) {
  const t = useT();
  const [text, setText] = useState(start);
  const ready = !!text.trim() && !busy;
  return <form className="iw-answer" onSubmit={event => { event.preventDefault(); if (ready) send(text.trim()); }}>
    <textarea aria-label={t("mail.desk.to", { name: to })} placeholder={t("mail.desk.write")} value={text} autoFocus={focus} readOnly={busy} onChange={event => setText(event.target.value)}
      onKeyDown={event => {
        if (composing(event)) return;
        if (event.key === "Escape" && cancel) { event.preventDefault(); event.stopPropagation(); cancel(); }
        if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && ready) { event.preventDefault(); send(text.trim()); }
      }}/>
    <div className="iw-do"><Button variant="filled" size="sm" type="submit" disabled={!ready} aria-busy={busy}>{t("mail.desk.send")}</Button>
      {cancel && <Button variant="text" size="sm" onClick={cancel}>{t("workspace.cancel")}</Button>}{more}</div>
  </form>;
}

/** The letters that came in, the newest unread one first in line, answered and put away where they lie. */
export default function InboxWidget({ size, compact, preview }: WidgetProps) {
  const t = useT();
  const locale = useLocale();
  const { data, failed, retry, change, again } = useWidgetData<Post>(inbox, { events: EVENTS, sample: preview && { letters: [], unread: 2 } });
  const { busy, run } = useWidgetAction();
  const [front, setFront] = useState<string>();
  const [writing, setWriting] = useState<{ letter: string; text?: string }>();
  const checks = useRef(new Set<number>());
  useEffect(() => () => checks.current.forEach(timer => window.clearTimeout(timer)), []);
  const letters = useMemo((): Letter[] | undefined => preview ? (["offer", "expenses", "notes", "checks", "leave"] as const).map((id, index) => ({
    id, key: id, from: t(`mail.desk.sample.${id}From`), subject: t(`mail.desk.sample.${id}`), preview: t(`mail.desk.sample.${id}Text`), at: Date.now() - [12, 44, 1500, 1620, 3100][index] * 60000, unread: index < 2, mine: true,
    ...(id === "notes" && { person: "sample-notes", picture: "/avatars/fluent/107.webp" }),
  })) : data?.letters.map(({ box, mail }) => ({
    id: mail.id, sent: mail.messageId, key: keyOf(box, mail), box, from: mail.from, subject: mail.subject || t("mail.web.noSubject"), preview: mail.preview, at: mail.receivedAt, unread: mail.unread, mine: mail.to.includes(box.address),
  })).sort((a, b) => b.at - a.at), [preview, data, t]);
  const count = data?.unread ?? 0;
  useWidgetReport({ empty: letters?.length === 0, headline: count ? t("mail.desk.headline", { count }) : undefined });
  if (!letters) return <Widget compact={compact}><WidgetWaiting failed={failed} retry={retry}/></Widget>;
  if (!letters.length) return <Widget compact={compact}><WidgetEmpty title={t("mail.desk.none")}/></Widget>;

  const time = (at: number) => formatWhen(at, locale);
  const may = ({ box, unread }: Letter, what: "archive" | "read") => preview ? what !== "read" || unread : !!box && rowActions(box, "inbox", unread).includes(what);
  const open = (letter: Letter) => ({ href: address(letter), title: t("mail.desk.open", { subject: letter.subject }) });
  const answerable = ({ box }: Letter) => preview || !!box?.rights.sendAs;
  const seen = (letter: Letter, unread: boolean) => change(post => ({
    letters: post.letters.map(entry => keyOf(entry.box, entry.mail) === letter.key ? { ...entry, mail: { ...entry.mail, unread } } : entry), unread: Math.max(0, post.unread + (unread ? 1 : -1)),
  }));
  /** On many servers a message gets another id where it is moved to. The one it was sent with stays, and finds it there. */
  async function unarchive({ box, id, sent, subject }: Letter) {
    const moved = sent ? await mailApi.search(box!.address, { folder: "all", subject }, 0, 50).catch(() => undefined) : undefined;
    await mailApi.move(box!.address, [moved?.messages.find(({ messageId }) => messageId === sent)?.id ?? id], "inbox");
  }
  /** Shows the change first and takes it back when the mail server does not agree. */
  const act = (name: string, first: () => void, work: () => Promise<unknown>, text: string, undo: () => Promise<unknown>) => void run(name, async () => {
    first();
    try { await work(); } catch (problem) { again(); throw problem; }
  }, { text, undo: () => undo().then(again) });
  const archive = (letter: Letter) => act("archive" + letter.key, () => change(post => ({
    letters: post.letters.filter(({ box, mail }) => keyOf(box, mail) !== letter.key), unread: Math.max(0, post.unread - Number(letter.unread)),
  })), () => mailApi.move(letter.box!.address, [letter.id], "archive"), t("mail.desk.archived", { subject: letter.subject }), () => unarchive(letter));
  const mark = (letter: Letter) => act("read" + letter.key, () => { seen(letter, false); setFront(letter.key); },
    () => mailApi.mark(letter.box!.address, [letter.id], true), t("mail.desk.marked", { subject: letter.subject }), () => mailApi.mark(letter.box!.address, [letter.id], false));

  /** Answers as Web Mail does: to where the sender asks for replies, held back for as long as it can be undone. */
  async function reply(letter: Letter, text: string, draft?: MailMessage) {
    const box = letter.box!;
    let held: HeldSend | undefined;
    const sent = await run("send", async () => {
      const send = crypto.randomUUID();
      if (draft) {
        const { to, cc, bcc, subject } = draft;
        const kept = text === said(draft.text) ? draft.id : (await mailApi.saveDraft({ mailbox: box.address, draft: draft.id, to, cc, bcc, subject, text, attachments: [], keep: draft.attachments.map(({ blobId }) => blobId) })).draft.id;
        held = await mailApi.sendDraft(box.address, kept, send);
      } else {
        const { messages } = await mailApi.thread(box.address, letter.id);
        const mail = messages.find(({ id }) => id === letter.id)!;
        const to = mail.from === box.address ? mail.to : mail.replyTo.length ? mail.replyTo : [mail.from];
        const message = {
          mailbox: box.address, send, message: letter.id, to, cc: [], bcc: [], subject: /^re:/i.test(mail.subject) ? mail.subject : "Re: " + mail.subject, text, attachments: [],
          ...(mail.replyFrom && !mail.groupAddresses?.includes(to[0]) && { groupFrom: mail.replyFrom }),
        };
        held = await mailApi.reply(message);
      }
      setWriting(undefined);
      setFront(letter.key);
      if (letter.unread && may(letter, "read")) { seen(letter, false); void mailApi.mark(box.address, [letter.id], true).catch(again); }
      watch(box.address, held, letter);
    }, () => ({ text: t("mail.desk.sent", { name: letter.from }), undo: async () => {
      await mailApi.undo(box.address, held!.send);
      if (letter.unread && may(letter, "read")) await mailApi.mark(box.address, [letter.id], false).catch(() => {});
      setWriting({ letter: letter.key, text });
      again();
    } }));
    if (!sent) again();
  }
  /** The mail server is only asked once undoing is over. What it refuses then must not pass in silence. */
  function watch(mailbox: string, { send, remainingMs }: HeldSend, letter: Letter) {
    const timer = window.setTimeout(() => {
      checks.current.delete(timer);
      void mailApi.heldStatus(mailbox, send).then(({ error, outcome }) => {
        if (error || outcome?.state === "refused") void run("refused", async () => {}, { text: t("mail.desk.unsent", { name: letter.from }) });
      }, () => {});
    }, remainingMs + 6000);
    checks.current.add(timer);
  }

  const first = letters.find(({ unread }) => unread) ?? letters[0];
  const letter = letters.find(({ key }) => key === (writing?.letter ?? front)) ?? first;
  const face = (each: Letter, large: number) => <PersonChip id={each.person} name={each.from} picture={each.picture} size={large} avatarOnly embedded defer={preview}/>;
  const icons = (each: Letter, answer: boolean) => <>
    {answer && answerable(each) && <button type="button" className="iw-act" aria-label={t("mail.desk.to", { name: each.from })} title={t("mail.web.reply")} onClick={() => setWriting({ letter: each.key })}><Reply size={20} aria-hidden/></button>}
    {may(each, "archive") && <button type="button" className="iw-act" disabled={!!busy} aria-label={t("mail.desk.archive", { subject: each.subject })} title={t("mail.web.archive")} onClick={() => archive(each)}><Archive size={20} aria-hidden/></button>}
    {may(each, "read") && <button type="button" className="iw-act" disabled={!!busy} aria-label={t("mail.desk.read", { subject: each.subject })} title={t("mail.files.markRead")} onClick={() => mark(each)}><MailOpen size={20} aria-hidden/></button>}
  </>;

  if (size === "icon") return <Widget compact={compact} className="iw">
    <a className="iw-icon" {...open(first)} aria-label={t("mail.desk.latest", { count, name: first.from, subject: first.subject })}>
      <Figure>{displayNumber(count)}</Figure>
      <span><b className="wk-head">{t("mail.desk.new")}</b>{!compact && <small className="wk-note"><UserText>{first.from.replace(/@.*$/, "")}</UserText></small>}</span>
    </a>
  </Widget>;
  if (size === "small" && writing) return <Widget compact={compact} className="iw">
    <div className="iw-reply"><p className="iw-line">{t("mail.desk.to", { name: letter.from })}</p>
      <Answer key={letter.key} to={letter.from} start={writing.text} focus busy={busy === "send"} send={text => void reply(letter, text)} cancel={() => setWriting(undefined)}/></div>
  </Widget>;
  if (size === "small") return <Widget compact={compact} className="iw">
    <div className="iw-from">{!compact && face(first, 24)}<UserText className="iw-line">{first.from}</UserText><time>{time(first.at)}</time></div>
    <a className="wk-title" data-lines={compact ? 3 : 1} {...open(first)}><UserText>{first.subject}</UserText></a>
    {!compact && <p className="wk-text" data-lines="2"><UserText>{first.preview}</UserText></p>}
    <div className="iw-foot">{count > 0 && <a className="wk-note" href="#/mail">{t("mail.desk.unread", { count })}</a>}<span className="iw-acts">{icons(first, true)}</span></div>
  </Widget>;
  if (size === "medium") return <Widget compact={compact} className="iw">
    <ul className="iw-cards">{[...letters].sort((a, b) => Number(b.unread) - Number(a.unread) || b.at - a.at).slice(0, compact ? 2 : 3).map(each => <li key={each.key} data-unread={each.unread || undefined}>
      <a className="iw-open" {...open(each)} aria-label={t("mail.desk.latest", { count: 0, name: each.from, subject: each.subject })}/>
      <span className="iw-from">{!compact && face(each, 24)}<UserText className="iw-line">{each.from}</UserText><time>{time(each.at)}</time></span>
      <strong className="wk-head" data-lines={compact ? 2 : 1}><UserText>{each.subject}</UserText></strong>
      <span className="wk-text" data-lines={compact ? 2 : 3}><UserText>{each.preview}</UserText></span>
      <span className="iw-acts">{icons(each, false)}</span>
    </li>)}</ul>
  </Widget>;
  // On a phone the open letter takes the room, and only the next one waits above it.
  const rows = compact ? [...letters].sort((a, b) => Number(b.unread) - Number(a.unread) || b.at - a.at).filter(each => each !== letter).slice(0, 1) : letters.slice(0, 6);
  return <Widget compact={compact} className="iw">
    <div className="iw-desk" data-writing={!!writing || undefined}>
      <ul className="iw-list">{rows.map(each => <li key={each.key}>
        <button type="button" aria-pressed={compact ? undefined : each === letter} data-unread={each.unread || undefined} onClick={() => { setFront(each.key); setWriting(undefined); }}>
          <i role="img" aria-label={each.unread ? t("mail.desk.new") : undefined} aria-hidden={!each.unread || undefined}/>
          <span><b><UserText>{each.subject}</UserText></b><small><UserText>{each.from}</UserText></small></span><time>{time(each.at)}</time>
        </button>
      </li>)}</ul>
      <Sheet key={letter.key} letter={letter} compact={compact} preview={preview} face={face} when={time(letter.at)} open={open(letter)}>{(draft, body) => {
        const written = writing?.letter === letter.key ? writing : undefined;
        const quiet = <>
          {may(letter, "archive") && <Button variant="tonal" size="sm" disabled={!!busy} onClick={() => archive(letter)}>{t("mail.web.archive")}</Button>}
          {may(letter, "read") && <Button variant="tonal" size="sm" disabled={!!busy} onClick={() => mark(letter)}>{t("mail.files.markRead")}</Button>}
        </>;
        if (written || draft && answerable(letter)) return <Answer key={draft?.id ?? "new"} to={letter.from} start={written?.text ?? body} focus={!!written} busy={busy === "send"} send={text => void reply(letter, text, draft)}
          cancel={written && !draft ? () => setWriting(undefined) : undefined} more={!written && <span className="iw-acts">{icons(letter, false)}</span>}/>;
        return <div className="iw-do">{answerable(letter) && <Button variant="filled" size="sm" onClick={() => setWriting({ letter: letter.key })}>{t("mail.web.reply")}</Button>}{quiet}</div>;
      }}</Sheet>
    </div>
  </Widget>;
}

/** The chosen mail in full, and under it what can be done about it. */
function Sheet({ letter, compact, preview, face, when, open, children }: {
  letter: Letter; compact: boolean; preview?: true; face(letter: Letter, size: number): ReactNode; when: string; open: { href: string; title: string }; children(draft: MailMessage | undefined, text: string | undefined): ReactNode;
}) {
  const t = useT();
  const { id, box } = letter;
  const mailbox = box?.address;
  const load = useCallback(async () => mailbox ? (await mailApi.thread(mailbox, id)).messages : [], [mailbox, id]);
  const { data } = useWidgetData(load, { events: EVENTS, sample: preview && [] as MailMessage[] });
  const mail = data?.find(message => message.id === id);
  // What a person or their assistant has begun to answer is kept as a draft in the same conversation.
  const draft = data?.filter(message => message.draft).at(-1);
  const drafted = draft ? said(draft.text) : preview ? t("mail.desk.sample.draft") : undefined;
  return <article className="iw-sheet-paper">
    <header>{!compact && face(letter, 40)}<span><b><UserText>{letter.from}</UserText></b><small>{letter.mine && !compact ? t("mail.desk.toMe", { time: when }) : when}</small></span></header>
    <a className="iw-title" {...open}><UserText>{letter.subject}</UserText></a>
    <div className="iw-body" tabIndex={0} role="group" aria-label={t("mail.desk.text")}>{(mail ? said(mail.text) : letter.preview).split(/\n{2,}|\n(?=.{40})/).map((part, index) => <p key={index}><UserText>{part}</UserText></p>)}</div>
    {drafted && <p className="iw-drafted">{t("mail.desk.drafted")}</p>}
    {children(draft ?? (preview && drafted ? {} as MailMessage : undefined), drafted)}
  </article>;
}
