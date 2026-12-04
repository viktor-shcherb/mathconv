// The playground state in the URL fragment, so that a link reproduces it.
//
// The fragment is `#s=` followed by a kind letter and the state as
// base64url: `j` for the JSON text, `z` for the JSON text compressed with
// raw DEFLATE. The shorter of the two is used.

const PREFIX = "#s=";

function toBase64Url(bytes) {
  let binary = "";
  for (let start = 0; start < bytes.length; start += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(start, start + 0x8000));
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function fromBase64Url(text) {
  const binary = atob(text.replace(/-/g, "+").replace(/_/g, "/"));
  return Uint8Array.from(binary, (character) => character.charCodeAt(0));
}

async function through(stream, bytes) {
  const piped = new Blob([bytes]).stream().pipeThrough(stream);
  return new Uint8Array(await new Response(piped).arrayBuffer());
}

/** The fragment that holds `state`. */
export async function encode(state) {
  const bytes = new TextEncoder().encode(JSON.stringify(state));
  const plain = "j" + toBase64Url(bytes);
  if (typeof CompressionStream === "undefined") {
    return PREFIX + plain;
  }
  const packed = "z" + toBase64Url(await through(new CompressionStream("deflate-raw"), bytes));
  return PREFIX + (packed.length < plain.length ? packed : plain);
}

/**
 * The state held by a fragment, `null` when the fragment holds none, or
 * an `Error` when it cannot be read.
 */
export async function decode(fragment) {
  if (!fragment.startsWith(PREFIX)) {
    return null;
  }
  try {
    const kind = fragment.charAt(PREFIX.length);
    let bytes = fromBase64Url(fragment.slice(PREFIX.length + 1));
    if (kind === "z") {
      bytes = await through(new DecompressionStream("deflate-raw"), bytes);
    } else if (kind !== "j") {
      throw new Error(`unknown kind ${kind}`);
    }
    const state = JSON.parse(new TextDecoder().decode(bytes));
    if (typeof state !== "object" || state === null) {
      throw new Error("not an object");
    }
    return state;
  } catch (error) {
    return error instanceof Error ? error : new Error(String(error));
  }
}
