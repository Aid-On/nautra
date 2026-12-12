// SPDX-License-Identifier: Apache-2.0
// Runs one line in a worker: the workload, and the exit it reaches out
// through. The workload's memory holds no secret's value: only this script
// does, and the exit is nautra's own code (src/exit.almd).
import * as policy from "./policy.js";
import * as agent from "./agent.js";

const say = (kind, data) => postMessage({ kind, ...data });
const forbidden = /^(accept-encoding|connection|content-length|cookie|host|origin|referer|user-agent)$/i;

function placeholder() {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return "nautra-secret-" + [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
}

function send(run, method, url, headerText) {
  const headers = headerText.split("\n").filter(Boolean).map((line) => {
    const at = line.indexOf(":");
    return [line.slice(0, at).trim(), line.slice(at + 1).trim()];
  });
  const verdict = JSON.parse(policy.decide(run, JSON.stringify({ method, url, headers })));
  if (verdict.refusal) {
    say("exit", { url, refusal: verdict.refusal, headers });
    return "refused: " + verdict.refusal;
  }
  const xhr = new XMLHttpRequest();
  try {
    xhr.open(method, url, false);
    for (const [name, value] of verdict.headers) if (!forbidden.test(name)) xhr.setRequestHeader(name, value);
    xhr.send();
  } catch (e) {
    say("exit", { url, failed: "the browser did not let it through (CORS or the network)", sent: verdict.headers, used: verdict.used });
    return "failed: the browser did not let it through";
  }
  say("exit", { url, status: xhr.status, sent: verdict.headers, used: verdict.used });
  return xhr.status + "\n" + policy.scrub(run, xhr.responseText);
}

onmessage = async ({ data }) => {
  const decoder = new TextDecoder();
  const out = (chunk) => say("out", { text: decoder.decode(chunk, { stream: true }) });
  try {
    await policy.init();
    const parsed = JSON.parse(policy.parse_line(data.line));
    if (parsed.error) return say("done", { error: parsed.error });
    if (parsed.image !== "agent.wasm") return say("done", { error: "the playground has one workload, agent.wasm" });
    const run = { ...parsed, secrets: parsed.secrets.map((s) => ({ ...s, placeholder: placeholder(), value: data.values[s.name] ?? "" })) };
    const missing = run.secrets.find((s) => s.value === "");
    if (missing) return say("done", { error: `${missing.name} has no value: give it one above` });
    const text = JSON.stringify(run);
    say("start", { secrets: run.secrets.map(({ name, placeholder }) => ({ name, placeholder })) });
    const env = Object.fromEntries([...run.env, ...run.secrets.map((s) => [s.name, s.placeholder])]);
    await agent.init(undefined, {
      stdout: out,
      stderr: out,
      js: {
        env_get: (name) => env[name] ?? "",
        http_send: (method, url, headers) => send(text, method, url, headers),
      },
    });
    agent.run();
    say("done", {});
  } catch (e) {
    say("done", { error: String(e?.message ?? e) });
  }
};
