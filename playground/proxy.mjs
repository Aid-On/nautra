const MOST = 1 << 20;
const forbidden = /^(accept-encoding|connection|content-length|cookie|host|origin|referer|user-agent|proxy-connection|proxy-authorization|keep-alive|te|trailer|transfer-encoding|upgrade)$/i;
const enc = new TextEncoder();

async function readRequest(conn) {
  let got = new Uint8Array();
  const more = async () => {
    const chunk = await conn.read();
    if (!chunk) return false;
    const next = new Uint8Array(got.length + chunk.length);
    next.set(got);
    next.set(chunk, got.length);
    got = next;
    if (got.length > MOST) throw new Error("the request is larger than the playground takes");
    return true;
  };
  let end = -1;
  while ((end = new TextDecoder("latin1").decode(got).indexOf("\r\n\r\n")) < 0) if (!(await more())) return null;
  const head = new TextDecoder().decode(got.subarray(0, end)).split("\r\n");
  const [method, target] = head[0].split(" ");
  const headers = head.slice(1).map((l) => {
    const at = l.indexOf(":");
    return [l.slice(0, at).trim(), l.slice(at + 1).trim()];
  });
  const length = Number(headers.find(([n]) => /^content-length$/i.test(n))?.[1] ?? 0);
  while (got.length < end + 4 + length) if (!(await more())) break;
  return { method, target, headers, body: got.subarray(end + 4, end + 4 + length) };
}

function answer(status, reason, text) {
  const body = enc.encode(text);
  return new Uint8Array([...enc.encode(`HTTP/1.1 ${status} ${reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: ${body.length}\r\nConnection: close\r\n\r\n`), ...body]);
}

export function exitProxy({ decide, scrub, log }) {
  return async (conn) => {
    const asked = await readRequest(conn);
    if (!asked) return;
    let url;
    try {
      const host = asked.headers.find(([n]) => /^host$/i.test(n))?.[1] ?? conn.name;
      url = asked.target.startsWith("/") && host ? new URL(`http://${host}${asked.target}`) : new URL(asked.target);
    } catch {
      await conn.write(answer(400, "Bad Request", "nautra: the playground's exit takes a request through its proxy (http_proxy)\n"));
      return;
    }
    if (url.protocol === "http:") url.protocol = "https:";
    const headers = asked.headers.filter(([n]) => !/^proxy-/i.test(n));
    const verdict = decide(asked.method, url.href, headers);
    if (verdict.refusal) {
      log({ url: url.href, refusal: verdict.refusal, headers });
      await conn.write(answer(403, `Refused by Nautra: ${verdict.refusal.replace(/[^ -~]/g, "?")}`, `nautra: refused: ${verdict.refusal}\n`));
      return;
    }
    let status, text;
    try {
      const sent = verdict.headers.filter(([n]) => !forbidden.test(n));
      const body = asked.body.length && !/^(GET|HEAD)$/i.test(asked.method) ? asked.body : undefined;
      const r = await fetch(url.href, { method: asked.method, headers: sent, body, redirect: "manual" });
      status = r.status;
      text = scrub(await r.text());
    } catch {
      log({ url: url.href, failed: "the browser did not let it through (CORS or the network)", sent: verdict.headers, used: verdict.used });
      await conn.write(answer(502, "Not let through by the browser", "nautra: the browser did not let it through (CORS or the network)\n"));
      return;
    }
    log({ url: url.href, status, sent: verdict.headers, used: verdict.used });
    await conn.write(answer(status || 502, status >= 200 && status < 300 ? "OK" : "From the exit", text));
  };
}
