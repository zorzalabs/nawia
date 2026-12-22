// Share links: the code travels in the part of the address after `#`, which
// browsers never send to a server. It is compressed with deflate and written
// in base64 for URLs, so a typical program makes a link of a few hundred
// characters.

const PREFIX = "code=";

/// A link longer than this is not read. Browsers and chat apps cut long links
/// anyway, and decompressing one could take a lot of memory.
const MAX_LINK = 200_000;

/// The most code that a link may unpack to.
const MAX_CODE = 1_000_000;

export type Shared =
  | { kind: "none" }
  | { kind: "code"; code: string }
  | { kind: "broken"; reason: string };

export async function encode(code: string): Promise<string> {
  const stream = new Blob([code]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  const bytes = new Uint8Array(await new Response(stream).arrayBuffer());
  return PREFIX + base64url(bytes);
}

/// Reads the code from the part of a link after `#`.
export async function decode(hash: string): Promise<Shared> {
  const text = hash.replace(/^#/, "");
  if (!text.startsWith(PREFIX)) return { kind: "none" };
  const data = text.slice(PREFIX.length);
  if (data.length > MAX_LINK) {
    return { kind: "broken", reason: "This link is too long to be read." };
  }
  try {
    const bytes = fromBase64url(data);
    const stream = new Blob([bytes as BlobPart])
      .stream()
      .pipeThrough(new DecompressionStream("deflate-raw"))
      .pipeThrough(new TextDecoderStream("utf-8", { fatal: true }));
    let code = "";
    const reader = stream.getReader();
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      code += value;
      if (code.length > MAX_CODE) {
        await reader.cancel();
        return { kind: "broken", reason: "The code in this link is too long to be shown." };
      }
    }
    return { kind: "code", code };
  } catch {
    return {
      kind: "broken",
      reason: "This link is broken, maybe because it was cut short when it was copied.",
    };
  }
}

function base64url(bytes: Uint8Array): string {
  let binary = "";
  for (let at = 0; at < bytes.length; at += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function fromBase64url(text: string): Uint8Array {
  if (!/^[A-Za-z0-9_-]*$/.test(text)) throw new Error("not base64");
  const binary = atob(text.replace(/-/g, "+").replace(/_/g, "/"));
  const bytes = new Uint8Array(binary.length);
  for (let at = 0; at < binary.length; at++) bytes[at] = binary.charCodeAt(at);
  return bytes;
}
