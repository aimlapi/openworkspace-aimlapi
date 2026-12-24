/**
 * Somebody who is in a call with the workspace's own page, for the walk `browser.rs` of the desktop client's Meet: the
 * installed Chrome without a window, told what to do line by line and answering line by line, as JSON. Its camera is
 * Chrome's stand-in, its microphone a tone and its screen a drawing, so nothing of this computer is opened.
 *
 *   node --experimental-strip-types scripts/desktop-call.ts <address> <file with the cookie> [without-h264] [through=<host and port>]
 *
 * With `through` the workspace keeps its address and is reached by another way, which the walk can cut: a page at that
 * other address would be a stranger to the server.
 */
import { chromium, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { createInterface } from "node:readline";

const [address, cookies, ...wishes] = process.argv.slice(2);
const through = wishes.find((wish) => wish.startsWith("through="))?.slice("through=".length);
const browser = await chromium.launch({
  channel: "chrome",
  args: ["--use-fake-device-for-media-stream=fps=30", "--use-fake-ui-for-media-stream", "--autoplay-policy=no-user-gesture-required", "--mute-audio",
    ...(through ? [`--host-resolver-rules=MAP ${new URL(address).host} ${through}`] : [])],
});
const context = await browser.newContext({ locale: "en-US", viewport: { width: 1280, height: 800 } });
await context.addCookies(readFileSync(cookies, "utf8").trim().split("; ").map((cookie) => {
  const at = cookie.indexOf("=");
  return { name: cookie.slice(0, at), value: cookie.slice(at + 1), url: address };
}));
await context.grantPermissions(["microphone", "camera"], { origin: address });
await context.addInitScript((h264: boolean) => {
  // A blank page has no devices.
  const devices = navigator.mediaDevices;
  if (!devices) return;
  Object.defineProperty(Navigator.prototype, "hardwareConcurrency", { configurable: true, get: () => 8 });
  const peers: RTCPeerConnection[] = [];
  Object.assign(window, { peers });
  const Native = RTCPeerConnection;
  window.RTCPeerConnection = class extends Native {
    constructor(configuration?: RTCConfiguration) {
      super(configuration);
      peers.push(this);
    }
  };
  if (!h264) {
    const add = Native.prototype.addTransceiver;
    Native.prototype.addTransceiver = function (of, init) {
      const made = add.call(this, of, init);
      if ((typeof of === "string" ? of : of.kind) === "video") {
        made.setCodecPreferences(RTCRtpReceiver.getCapabilities("video")!.codecs.filter((codec) => codec.mimeType !== "video/H264"));
      }
      return made;
    };
  }
  const camera = devices.getUserMedia.bind(devices);
  devices.getUserMedia = async (wish) => {
    const made = wish?.video ? await camera({ video: wish.video }) : new MediaStream();
    if (wish?.audio) {
      const sound = new AudioContext();
      const [tone, loud, to] = [new OscillatorNode(sound, { frequency: 520 }), new GainNode(sound, { gain: 0.3 }), new MediaStreamAudioDestinationNode(sound)];
      tone.connect(loud).connect(to);
      tone.start();
      made.addTrack(to.stream.getAudioTracks()[0]);
    }
    return made;
  };
  devices.getDisplayMedia = async () => {
    const canvas = Object.assign(document.createElement("canvas"), { width: 1280, height: 720 });
    const pen = canvas.getContext("2d")!;
    let step = 0;
    const draw = () => {
      pen.fillStyle = "#f8fafd";
      pen.fillRect(0, 0, 1280, 720);
      pen.fillStyle = "#1a73e8";
      pen.font = "64px sans-serif";
      pen.fillText("A screen from the page", 80, 160);
      pen.fillRect(80, 240, 40 + (step++ * 12) % 1080, 60);
    };
    draw();
    setInterval(draw, 100);
    return canvas.captureStream(10);
  };
}, !wishes.includes("without-h264"));
const page = await context.newPage();
const control = (name: string) => page.locator(".mc-controls").getByRole("button", { name, exact: true });

/** What the page shows and what its connections carry at this moment. */
const state = (of: Page) => of.evaluate(async () => {
  const shown = [...document.querySelectorAll<HTMLVideoElement>('[data-testid="tile"] video, [data-testid="screen"] video')].map((video) => ({
    who: video.closest<HTMLElement>("[data-participant]")?.dataset.participant ?? "",
    screen: !!video.closest('[data-testid="screen"]'),
    width: video.videoWidth, height: video.videoHeight,
    frames: video.getVideoPlaybackQuality().totalVideoFrames,
  }));
  const { peers } = window as unknown as { peers: RTCPeerConnection[] };
  const received: Record<string, unknown>[] = [], sent: Record<string, unknown>[] = [];
  for (const peer of peers.filter((one) => one.connectionState !== "closed")) {
    const report = await peer.getStats();
    for (const entry of report.values()) {
      const codec = report.get(entry.codecId)?.mimeType;
      if (entry.type === "inbound-rtp") {
        received.push({ kind: entry.kind, codec, frames: entry.framesDecoded, arrived: entry.framesReceived, width: entry.frameWidth, height: entry.frameHeight, packets: entry.packetsReceived, energy: entry.totalAudioEnergy });
      } else if (entry.type === "outbound-rtp") {
        sent.push({ kind: entry.kind, codec, rid: entry.rid, frames: entry.framesEncoded, width: entry.frameWidth, height: entry.frameHeight, packets: entry.packetsSent });
      }
    }
  }
  const notice = ["Reconnecting audio and video", "Audio and video ended"].find((text) => document.body.innerText.includes(text));
  return { shown, received, sent, notice, states: peers.map((one) => one.connectionState) };
});

type Asked = { act: string; code?: string; path?: string };
const acts: Record<string, (asked: Asked) => Promise<unknown>> = {
  async join({ code }) {
    await page.goto(`${address}/#/meet/${code}`);
    await page.getByRole("button", { name: "Turn on microphone" }).click();
    await page.getByRole("button", { name: "Turn on camera" }).click();
    await page.getByRole("button", { name: "Join now" }).click();
    await control("Turn off camera").waitFor({ timeout: 45_000 });
  },
  async share() {
    await control("Share screen or present a file").click();
    await page.getByRole("menuitem", { name: "Share screen", exact: true }).click();
  },
  stopSharing: () => page.getByRole("button", { name: "Stop presenting", exact: true }).first().click(),
  state: () => state(page),
  shot: ({ path }) => page.screenshot({ path }),
  leave: () => control("Leave call").click(),
};

console.log(JSON.stringify({ ready: true }));
for await (const line of createInterface({ input: process.stdin })) {
  const asked = JSON.parse(line) as Asked;
  if (asked.act === "close") break;
  try {
    console.log(JSON.stringify({ answer: await acts[asked.act](asked) ?? null }));
  } catch (error) {
    // What it looked like then says more than the button that was not there.
    if (process.env.OWS_PICTURES) await page.screenshot({ path: `${process.env.OWS_PICTURES}/page-trouble.png` }).catch(() => undefined);
    console.log(JSON.stringify({ error: String(error) }));
  }
}
await browser.close();
process.exit(0);
