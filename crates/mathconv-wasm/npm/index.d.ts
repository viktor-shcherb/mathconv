/** The version of the package, such as `0.1.0` or `0.1.0-alpha.4`. */
export const version: string;

/**
 * Where `init` loads the WebAssembly module from: its address, a fetch
 * `Request` or `Response`, its bytes, or the compiled module, or a promise
 * of any of these.
 */
export type ModuleSource =
  | string
  | URL
  | Request
  | Response
  | BufferSource
  | WebAssembly.Module
  | Promise<string | URL | Request | Response | BufferSource | WebAssembly.Module>;

/**
 * Loads the WebAssembly module, by default from its file next to the
 * package's JavaScript. Call it once before converting; later calls do
 * nothing. In Node.js and Deno the module is loaded on import.
 */
export function init(source?: ModuleSource): Promise<void>;

/**
 * Loads the WebAssembly module from its bytes or the compiled module,
 * synchronously. Later calls do nothing.
 */
export function initSync(source: BufferSource | WebAssembly.Module): void;

// formats:start
/** The source formats. */
export type Source = "mathml" | "latex" | "text";

/** The target formats. */
export type Target = "latex" | "text" | "mathml";

/** The formats of a conversion and the options of the engine. */
export interface Options {
  /** The source format; `mathml` by default. */
  source?: Source;
  /** The target format; `latex` by default. */
  target?: Target;
  /** Returns the formula's carried TeX, when it has suitable carried TeX, instead of converting the markup; target `latex` only. */
  prefer_carried_tex?: boolean;
  /** Leaves out the labels of table rows, such as equation numbers; source `mathml` and `latex` only. */
  drop_labels?: boolean;
  /** LaTeX macro definitions, such as `\newcommand`, that every formula of the converter can use; source `latex` only. */
  preamble?: string;
  /** The math delimiters around the body; `none` by default; target `latex` only. */
  delimiters?: "none" | "dollar" | "paren";
}

/** The codes of the fallbacks. */
export type FallbackCode =
  | "no-math"
  | "extra-math"
  | "unknown-element"
  | "content-markup"
  | "elementary-math"
  | "glyph"
  | "child-count"
  | "error-element"
  | "unknown-entity"
  | "unknown-command"
  | "unknown-environment"
  | "unbalanced-group"
  | "macro-limit"
  | "unmapped-character"
  | "unsupported-notation"
  | "depth-limit"
  | "size-limit";
// formats:end

/** A part of the input that a conversion could not convert. */
export interface Fallback {
  /** The fallback code, such as `unknown-element`. */
  code: FallbackCode;
  /** The element, entity, character or notation concerned. */
  detail: string;
}

/** The result of one conversion. */
export interface Result {
  /** The formula in the target format. */
  output: string;
  /** Whether the formula is a display formula. */
  display: boolean;
  /** Where the output came from: converted markup, or carried TeX from an annotation or `alttext`. */
  takenFrom: "markup" | "annotation" | "alttext";
  /** Every fallback, in input order; empty for carried TeX. */
  fallbacks: Fallback[];
}

/**
 * Converts one formula to a string.
 *
 * @throws {TypeError} for an input that is not a string or an option value of the wrong type.
 * @throws {Error} for an unknown format, option or value, or an option that does not belong to the formats.
 */
export function convert(text: string, options?: Options): string;

/**
 * Converts formulas from a source format to a target format. Converters
 * are immutable.
 */
export class Converter {
  /**
   * @throws {TypeError} for an option value of the wrong type.
   * @throws {Error} for an unknown format, option or value, or an option that does not belong to the formats.
   */
  constructor(options?: Options);
  /** Converts one formula to a string. */
  convert(text: string): string;
  /** Converts one formula to a `Result`. */
  result(text: string): Result;
  /** Converts formulas to strings, in input order. */
  convertBatch(texts: Iterable<string>): string[];
  /** Converts formulas to `Result` objects, in input order. */
  resultBatch(texts: Iterable<string>): Result[];
}
