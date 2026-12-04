// The public module of the npm package. The WebAssembly module is loaded
// by `init` or `initSync`; `node.js` loads it on import.

import load, {
  Converter as Engine,
  convert as convertWith,
  initSync as loadSync,
  input,
} from "./mathconv_glue.js";

export const version = "{{version}}";

/** The memory of the instantiated module, or `undefined` before `init`. */
let memory;
/** The input buffer in `memory`, as its address and size in bytes. */
let address = 0;
let size = 0;
let bytes = new Uint8Array(0);
const encoder = new TextEncoder();

export async function init(source) {
  if (memory === undefined) {
    const exports = await load(source === undefined ? undefined : { module_or_path: source });
    memory = exports.memory;
  }
}

export function initSync(source) {
  if (memory === undefined) {
    memory = loadSync({ module: source }).memory;
  }
}

function loaded() {
  if (memory === undefined) {
    throw new Error("mathconv is not initialised; call `await init()` first");
  }
}

/** The input buffer, at least `needed` bytes long. */
function buffer(needed) {
  if (needed > size) {
    size = Math.max(needed, 2 * size);
    address = input(size);
    bytes = new Uint8Array(memory.buffer, address, size);
  } else if (bytes.byteLength === 0) {
    // Growing the memory detaches the views of its old buffer.
    bytes = new Uint8Array(memory.buffer, address, size);
  }
  return bytes;
}

/**
 * Writes `text` as UTF-8 to the input buffer at `offset` and returns its
 * length in bytes. The buffer is first made as long as the text in code
 * units, which fits ASCII, and grows if the rest does not fit.
 */
function encode(text, offset) {
  let { read, written } = encoder.encodeInto(text, buffer(offset + text.length).subarray(offset));
  if (read < text.length) {
    // A UTF-16 code unit takes at most three bytes in UTF-8.
    const end = offset + written;
    const rest = buffer(end + 3 * (text.length - read)).subarray(end);
    written += encoder.encodeInto(text.slice(read), rest).written;
  }
  return written;
}

function notString(value, where) {
  return new TypeError(`${where} must be a string, not ${value === null ? "null" : typeof value}`);
}

/** Writes one input to the input buffer and returns its length in bytes. */
function write(text) {
  loaded();
  if (typeof text !== "string") {
    throw notString(text, "the input");
  }
  return encode(text, 0);
}

/** Writes the inputs to the input buffer and returns their lengths in bytes. */
function writeAll(texts) {
  loaded();
  if (!Array.isArray(texts)) {
    if (typeof texts === "string" || typeof texts?.[Symbol.iterator] !== "function") {
      throw new TypeError("the batch must be an array or another iterable of strings");
    }
    texts = Array.from(texts);
  }
  let units = 0;
  for (let index = 0; index < texts.length; index += 1) {
    const text = texts[index];
    if (typeof text !== "string") {
      throw notString(text, `item ${index} of the batch`);
    }
    units += text.length;
  }
  buffer(units);
  const lengths = new Uint32Array(texts.length);
  let used = 0;
  for (let index = 0; index < texts.length; index += 1) {
    const written = encode(texts[index], used);
    lengths[index] = written;
    used += written;
  }
  return lengths;
}

/** Cuts the joined outputs of a batch into the outputs. */
function split(joined, lengths) {
  const outputs = new Array(lengths.length);
  let start = 0;
  for (let index = 0; index < lengths.length; index += 1) {
    const end = start + lengths[index];
    outputs[index] = joined.slice(start, end);
    start = end;
  }
  return outputs;
}

/** The results of a batch from the text and the records of `Engine.results`. */
function results([text, records], count) {
  const all = new Array(count);
  let start = 0;
  let record = 0;
  const part = () => {
    const end = start + records[record];
    record += 1;
    const value = text.slice(start, end);
    start = end;
    return value;
  };
  for (let index = 0; index < count; index += 1) {
    const output = part();
    const display = records[record] === 1;
    record += 1;
    const takenFrom = part();
    const fallbacks = new Array(records[record]);
    record += 1;
    for (let fallback = 0; fallback < fallbacks.length; fallback += 1) {
      fallbacks[fallback] = { code: part(), detail: part() };
    }
    all[index] = { output, display, takenFrom, fallbacks };
  }
  return all;
}

export function convert(text, options) {
  const length = write(text);
  return convertWith(options, length);
}

export class Converter {
  #engine;

  constructor(options) {
    loaded();
    this.#engine = new Engine(options);
  }

  convert(text) {
    return this.#engine.convert(write(text));
  }

  result(text) {
    return results(this.#engine.results(new Uint32Array([write(text)])), 1)[0];
  }

  convertBatch(texts) {
    const lengths = writeAll(texts);
    return split(this.#engine.convert_batch(lengths), lengths);
  }

  resultBatch(texts) {
    const lengths = writeAll(texts);
    return results(this.#engine.results(lengths), lengths.length);
  }
}
